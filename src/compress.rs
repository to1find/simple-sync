use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use flate2::{write::GzEncoder, read::GzDecoder, Compression};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::io::{Error,ErrorKind};
use walkdir::WalkDir;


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
pub fn f_inv(input: &str, key: &[u8]) -> Result<String, String> {
    let decoded = URL_SAFE_NO_PAD.decode(input).map_err(|e| e.to_string())?;
    let xored: Vec<u8> = decoded
        .into_iter()
        .enumerate()
        .map(|(i, b)| b ^ key[i % key.len()])
        .collect();
    String::from_utf8(xored).map_err(|e| e.to_string())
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
pub fn deobfuscate_path(obf_path: &Path, key: &[u8]) -> Result<PathBuf, String> {
    let mut original = PathBuf::new();

    for component in obf_path.components() {
        match component {
            // 普通组件：需要解码
            Component::Normal(os_str) => {
                let s = os_str.to_string_lossy();       // 转换为字符串（假设为有效 UTF-8）
                let decoded = f_inv(&s, key)?;          // 解码，失败则传播错误
                original.push(decoded);
            }
            // 特殊组件（如 RootDir, CurDir, ParentDir）直接保留
            other => original.push(other.as_os_str()),
        }
    }

    Ok(original)
}

/// First pass: collect file info (size and hash)
fn get_file_info(root_path: &Path, sync_dir: &PathBuf) -> Result<HashMap<String, FileInfo>, Box<dyn std::error::Error>> {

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

pub fn form_sync(root_dir: &str, key: &[u8]) ->  Result<(), Box<dyn std::error::Error>> {
    let root_path = Path::new(root_dir);

    // If the root directory doesn't exist, create it (mainly for testing convenience)
    if !root_path.exists() {
        println!("Root directory '{}' does not exist. Please create it and add some files.", root_dir);
        return Ok(());
    }

    let sync_dir = root_path.join(".sync");
    let data_dir = sync_dir.join("data");

    // Ensure the `.sync/data` directory exists
    fs::create_dir_all(&data_dir)?;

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



pub fn update_all(root_dir: &str, key: &[u8]) -> Result<(), Box<dyn std::error::Error>> {

    let mut num: u64= 0;


    let root_path = Path::new(root_dir);

    // if the root directory doesn't exist, return Error
    fs::metadata(root_path).map_err(|e| {
        io::Error::new(io::ErrorKind::NotFound, format!("Root directory not found: {}", e))
    })?;

    let sync_dir = root_path.join(".sync");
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
    println!("{}",num);
    Ok(())
}