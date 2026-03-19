use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use flate2::{write::GzEncoder, read::GzDecoder, Compression};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File, remove_file};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::io::{Error,ErrorKind};
use walkdir::WalkDir;
use anyhow::{Result,Context};



/// Represents file metadata: (size_in_bytes, sha256_hash_hex)
pub type FileInfo = (u64, String);


/// generate key from password
pub fn get_key(password: &str) -> Vec<u8>{
    let key = password.as_bytes().to_vec();
    key

}

/// Obfuscates a string using XOR with a fixed key and URL-safe Base64 encoding.
/// This ensures the resulting string is a valid filename component.
pub fn f(input: &str,key: &[u8] ) -> String {
    let xored: Vec<u8> = input
        .bytes()
        .enumerate()
        .map(|(i, b)| b ^ key[i % key.len()])
        .collect();
    URL_SAFE_NO_PAD.encode(&xored)
}

/// Reverses the obfuscation function `f`.
#[allow(dead_code)]
pub fn f_inv(input: &str, key: &[u8]) -> Result<String> {
    let decoded = URL_SAFE_NO_PAD.decode(input).context("decode failed, check your password")?;               // base64 解码错误自动转换
    let xored: Vec<u8> = decoded
        .into_iter()
        .enumerate()
        .map(|(i, b)| b ^ key[i % key.len()])
        .collect();
    Ok(String::from_utf8(xored).context("decode string failed")?)  
    

}



/// Applies the obfuscation function `f` to every component of a relative path.
pub fn obfuscate_path(path: &Path, key: &[u8]) -> PathBuf {
    let mut obf_path = PathBuf::new();
    for component in path.components() {
        if let Component::Normal(os_str) = component {
            let s = os_str.to_string_lossy();
            obf_path.push(f(&s, key));
        } else {
            obf_path.push(component);
        }
    }
    obf_path
}

/// 反混淆路径：将 `obfuscate_path` 生成的路径还原为原始路径。
/// 返回 `Result<PathBuf, String>`，解码失败时返回错误信息。
pub fn deobfuscate_path(obf_path: &Path, key: &[u8]) -> Result<PathBuf> {
    let mut original = PathBuf::new();

    for component in obf_path.components() {
        match component {
            // 普通组件：需要解码
            Component::Normal(os_str) => {
                let s = os_str.to_string_lossy();       // 转换为字符串（假设为有效 UTF-8）
                // println!("{}",s);
                let decoded = f_inv(&s, key).context("decode path failed")?;          // 解码，失败则传播错误
                original.push(decoded);
            }
            // 特殊组件（如 RootDir, CurDir, ParentDir）直接保留
            other => original.push(other.as_os_str()),
        }
    }

    Ok(original)
}

/// First pass: collect file info (size and hash)
fn get_file_info(root_path: &Path, sync_dir: &PathBuf) -> Result<HashMap<String, FileInfo>> {

    let mut file_info_map: HashMap<String, FileInfo> = HashMap::new();

   for entry in WalkDir::new(root_path).into_iter().filter_map(|e| e.ok()) {
        let path = entry.path();

        // Skip directories and the `.sync` directory itself
        if !path.is_file() || path.starts_with(&sync_dir) {
            continue;
        }

        // Get relative path
        let rel_path = path.strip_prefix(root_path).map_err(|e| {
            io::Error::new(io::ErrorKind::Other, format!("Failed to strip prefix: {}", e))
        })?;

        // Convert path to standard string representation
        let rel_path_str = rel_path.to_string_lossy().replace("\\", "/");

        // Get file size
        let size = entry.metadata()?.len();

        // Calculate SHA256 hash
        let mut file = File::open(path)?;
        let mut hasher = Sha256::new();
        io::copy(&mut file, &mut hasher)?;
        let hash = hex::encode(hasher.finalize());

        file_info_map.insert(rel_path_str, (size, hash));
    } 

    Ok(file_info_map)
}

fn clear_sync_dir(sync_dir: &PathBuf) -> Result<()> {

    // 仅当目录存在且是目录时才进行清空操作
    if sync_dir.exists() && sync_dir.is_dir() {
        // 遍历目录内容
        for entry in fs::read_dir(sync_dir)? {
            let entry = entry?;
            let path = entry.path();

            if path.is_dir() {
                // 递归删除子目录
                fs::remove_dir_all(path).context("子目录删除失败")?;
            } else {
                // 删除文件
                fs::remove_file(path).context("文件删除失败")?;
            }
        }
    }

    Ok(())
}

pub fn form_sync(root_dir: &str, key: &[u8], tag: &str) ->  Result<()> {
    let root_path = Path::new(root_dir);

    // If the root directory doesn't exist, create it (mainly for testing convenience)
    if !root_path.exists() {
        println!("Root directory '{}' does not exist. Please create it and add some files.", root_dir);
        return Ok(());
    }

    let sync_dir = root_path.join((format!(".{}{}",tag,"sync")));
    clear_sync_dir(&sync_dir);
    let data_dir = sync_dir.join("data");

    // Ensure the `.sync/data` directory exists
    println!("1:{:?}", data_dir);
    fs::create_dir_all(&data_dir)?;
    println!("2");

    // First pass: collect file info (size and hash)
    let file_info_map = get_file_info(root_path, &sync_dir)?;

    // Second pass: obfuscate, compress, and save
    let mut obfuscated_map: HashMap<String, FileInfo> = HashMap::new();

    for (rel_path_str, info) in file_info_map {
        let rel_path = Path::new(&rel_path_str);
        
        // Obfuscate the relative path
        let obf_rel_path = obfuscate_path(rel_path ,key);
        let obf_rel_path_str = obf_rel_path.to_string_lossy().replace("\\", "/");

        // Record the new obfuscated path to info mapping
        obfuscated_map.insert(obf_rel_path_str, info);

        // Paths for compression source and destination
        let src_path = root_path.join(rel_path);
        let dst_path = sync_dir.join(&obf_rel_path);

        // Ensure parent directories of the destination path exist
        if let Some(parent) = dst_path.parent() {
            fs::create_dir_all(parent)?;
        }

        // Compress the file content and write to the obfuscated path
        let mut src_file = File::open(&src_path)?;
        let dst_file = File::create(&dst_path)?;

        let mut encoder = GzEncoder::new(dst_file, Compression::default());
        io::copy(&mut src_file, &mut encoder)?;
        encoder.finish()?;
    }

    // Save metadata
    let metadata_path = data_dir.join("metadata.bin");
    let metadata_bytes = bincode::serialize(&obfuscated_map).map_err(|e| {
        io::Error::new(io::ErrorKind::Other, format!("Failed to serialize metadata: {}", e))
    })?;
    fs::write(metadata_path, metadata_bytes)?;

    println!("Sync processing completed successfully.");
    Ok(())
}

pub fn backup_all (root_dir: &str, key: &[u8], tag: &str)-> Result<()> {
    let mut num1: usize = 0;
    let mut num2: usize = 0;


    let root_path = Path::new(root_dir);

    // if the root directory doesn't exist, return Error
    fs::metadata(root_path).map_err(|e| {
        io::Error::new(io::ErrorKind::NotFound, format!("Root directory not found: {}", e))
    })?;

    let sync_dir = root_path.join(format!(".{}{}",tag,"sync"));
    let data_dir = sync_dir.join("data");

    // 检查 .sync 目录是否存在
    fs::metadata(&sync_dir).map_err(|e| {
        io::Error::new(io::ErrorKind::NotFound, format!(".sync directory is missing: {}", e))
    })?;

    // 检查 data 目录是否存在
    fs::metadata(&data_dir).map_err(|e| {
        io::Error::new(io::ErrorKind::NotFound, format!(".sync/data directory is missing: {}", e))
    })?;

    // First pass: read data from metadata.bin
    let metadata_path = data_dir.join("metadata.bin");
    let bytes = fs::read(metadata_path)?;                 
    // 读取文件字节
    let mut obfuscated_map: HashMap<String, FileInfo> = bincode::deserialize(&bytes)
        .map_err(|e| Error::new(ErrorKind::Other, e))?;

    // get current information 
    let current_file_info: HashMap<String,FileInfo> = get_file_info(root_path, &sync_dir)?;
    // Second pass: get real path from obfuscated_map
    
    // 遍历当前目录，将多余文件添加到/.sync
    for (rel_path_str, info) in &current_file_info {
        let rel_path = Path::new(rel_path_str);
        let rel_path_str = rel_path.to_string_lossy().replace("\\", "/");


        let obf_rel_path = obfuscate_path(rel_path, key);
        let obf_rel_path_str = obf_rel_path.to_string_lossy().replace("\\", "/");

        // 检查.sync中文件元数据是否相等
        if obfuscated_map.get(&obf_rel_path_str).map_or(true, |v| v != info) {
            // 元数据不同，执行压缩操作
            let src_path = root_path.join(rel_path);
            let dst_path = sync_dir.join(obf_rel_path);

            // Ensure parent directories of the destination path exist
            if let Some(parent) = dst_path.parent() {
                fs::create_dir_all(parent)?;
            }

            // Compress the file content and write to the obfuscated path
            let mut src_file = File::open(&src_path)?;
            let dst_file = File::create(&dst_path)?;

            let mut encoder = GzEncoder::new(dst_file, Compression::default());
            io::copy(&mut src_file, &mut encoder)?;
            encoder.finish()?;

            // 在元数据中添加相关数据
            obfuscated_map.insert(obf_rel_path_str,info.clone());

            num1 += 1;
            }
    }

    // 遍历/.sync目录，将多余文件删除
    let mut keys_to_remove: Vec<String> = Vec::new();
    for (obf_rel_path, info) in &obfuscated_map {
        let obf_rel_path = Path::new(&obf_rel_path);
        let obf_rel_path_str = obf_rel_path.to_string_lossy().replace("\\", "/");

        let rel_path = deobfuscate_path(&obf_rel_path, key)?;
        let rel_path_str = rel_path.to_string_lossy().replace("\\", "/");

        // 如果现有目录中不存在对应的文件，则将其从.sync中删除
        if !current_file_info.contains_key(&rel_path_str) {
            let dst_path = sync_dir.join(obf_rel_path);
            println!("正在删除{:?}", dst_path);
            remove_file(dst_path)?;
            keys_to_remove.push(obf_rel_path_str);
            num2 += 1;
        }

    }   

    // 修改元数据
    for key in keys_to_remove {
        obfuscated_map.remove(&key);
    }
    // Save metadata
    let metadata_path = data_dir.join("metadata.bin");
    let metadata_bytes = bincode::serialize(&obfuscated_map).map_err(|e| {
        io::Error::new(io::ErrorKind::Other, format!("Failed to serialize metadata: {}", e))
    })?;
    fs::write(metadata_path, metadata_bytes)?;    
    println!("成功备份{}份文件",num1);
    println!("删除{}份不一致文件", num2);
    Ok(())    
}

pub fn update_all(root_dir: &str, key: &[u8], tag: &str) -> Result<()> {

    let mut num: u64= 0;


    let root_path = Path::new(root_dir);

    // if the root directory doesn't exist, return Error
    fs::metadata(root_path).map_err(|e| {
        io::Error::new(io::ErrorKind::NotFound, format!("Root directory not found: {}", e))
    })?;

    let sync_dir = root_path.join(format!(".{}{}",tag,"sync"));
    let data_dir = sync_dir.join("data");

    // 检查 .sync 目录是否存在
    fs::metadata(&sync_dir).map_err(|e| {
        io::Error::new(io::ErrorKind::NotFound, format!(".sync directory is missing: {}", e))
    })?;

    // 检查 data 目录是否存在
    fs::metadata(&data_dir).map_err(|e| {
        io::Error::new(io::ErrorKind::NotFound, format!(".sync/data directory is missing: {}", e))
    })?;

    // First pass: read data from metadata.bin
    let metadata_path = data_dir.join("metadata.bin");
    let bytes = fs::read(metadata_path)?;                 // 读取文件字节
    let obfuscated_map: HashMap<String, FileInfo> = bincode::deserialize(&bytes)
        .map_err(|e| Error::new(ErrorKind::Other, e))?;

    // get current information 
    let current_file_info: HashMap<String,FileInfo> = get_file_info(root_path, &sync_dir)?;
    // Second pass: get real path from obfuscated_map
    // let mut file_info_map: HashMap<String, FileInfo> = HashMap::new();
    
    for (obf_rel_path_str, info) in obfuscated_map {

        // get the real path
        let obf_rel = Path::new(&obf_rel_path_str);
        let rel_path = deobfuscate_path(obf_rel, key)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        let rel_path_str = rel_path.to_string_lossy().replace("\\", "/");

        // generate file_info_map
        // file_info_map.insert(rel_path_str.to_string(), info);

        // --- MODIFICATION START ---
        // Check if the file already exists in current_file_info with the same FileInfo
        let should_decompress = match current_file_info.get(&rel_path_str) {
            Some(current_info) if current_info == &info => false, // same, skip
            _ => true, // not present or different, decompress
        };


        if should_decompress {
            // Paths for compression source and destination
            let src_path = sync_dir.join(&obf_rel_path_str);   // 从 .sync/混淆路径 读取
            let dst_path = root_path.join(&rel_path_str);      // 写回 根目录/原始路径

            // decompress all files
            let src_file = File::open(src_path)?;
            if let Some(parent) = dst_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut dst_file = File::create(dst_path)?;

            // decompress
            let mut decoder = GzDecoder::new(src_file);
            io::copy(&mut decoder, &mut dst_file)?;

            num = num + 1;
        }
        // --- MODIFICATION END ---
    }
    println!("成功备份{}份文件",num);

    Ok(())
}