use std::env;
use anyhow::{Result,Context};
use clap::{Parser, Subcommand, builder::Str};

mod compress;

use compress::{get_key,form_sync,update_all, backup_all};


#[derive(Parser)]
#[command(author, version, about = "备份工具")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 首次备份（覆盖所有）
    #[command(name = "0")]
    Full {
        /// 根目录路径
        path: String,
        /// 密码
        password: String,
        /// 同步文件夹标签
        tag: String,
    },
    /// 简单备份（不覆盖）
    #[command(name = "1")]
    Simple {
        path: String,
        password: String,
        tag: String,
    },
    /// 增量更新
    #[command(name = "2")]
    Update {
        path: String,
        password: String,
        tag: String,
    },
}


fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Full { path, password, tag } => {
            let key = get_key(&password);
            form_sync(&path, &key, &tag).context("首次备份失败")?;
        }
        Commands::Simple { path, password , tag} => {
            let key = get_key(&password);
            backup_all(&path, &key, &tag).context("备份失败")?;
        }
        Commands::Update { path, password, tag } => {
            let key = get_key(&password);
            update_all(&path, &key, &tag).context("更新失败")?;
        }
    }

    Ok(())
}


#[cfg(test)]
mod tests {
    use crate::compress::{deobfuscate_path, obfuscate_path};
    use std::path::{Component, Path, PathBuf};

    use super::*;  // 导入外部模块（也就是上面的 add 函数）

    #[test]
    fn test_obfuscate() {
        let password = "寒来暑往";
        let key = &get_key(password);

        let str1 = "/program/hello/goodbye/1.md".to_string();
        let path1 = Path::new(&str1);

        let obf_path1 = obfuscate_path(path1, key);
        let obf_str1 = obf_path1.to_str();

        println!("{:?}", obf_str1);

        let path2 = deobfuscate_path(&obf_path1, key).unwrap();
        println!("{:?}", path2);
        println!("{:?}", path1 == path2);

    }
}