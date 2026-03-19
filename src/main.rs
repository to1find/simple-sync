use std::env;
use anyhow::{Result,Context};
use clap::{Parser, Subcommand};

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
    },
    /// 简单备份（不覆盖）
    #[command(name = "1")]
    Simple {
        path: String,
        password: String,
    },
    /// 增量更新
    #[command(name = "2")]
    Update {
        path: String,
        password: String,
    },
}


fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Full { path, password } => {
            let key = get_key(&password);
            form_sync(&path, &key).context("首次备份失败")?;
        }
        Commands::Simple { path, password } => {
            let key = get_key(&password);
            backup_all(&path, &key).context("备份失败")?;
        }
        Commands::Update { path, password } => {
            let key = get_key(&password);
            update_all(&path, &key).context("更新失败")?;
        }
    }

    Ok(())
}

// fn main() -> Result<()> {
//     // 收集所有命令行参数
//     let args: Vec<String> = env::args().collect();
    

//     // 检查参数数量是否符合预期（程序名 + 两个参数）
//     if args.len() == 4 {
//         // 使用 match 匹配第二个参数（索引 1）的字符串内容
//         match args[1].as_str() {
//             // 如果是0，则备份所有文件
//             "0" => {
//                 let root_dir = &args[2];
//                 let password = &args[3];

//                 let key = &get_key(password);

//                 form_sync(root_dir, key).context("首次备份失败")?;
//             }
//             // 如果 args[1] 是 "1"，则执行f进行简单的备份
//             "1" => {
//                 let root_dir = &args[2];
//                 let password = &args[3];

//                 let key = &get_key(password);

//                 backup_all(root_dir, key).context("备份失败")?;

//             },          
//             "2" => {
//                 let root_dir = &args[2];
//                 let password = &args[3];

//                 let key = &get_key(password);

//                 update_all(root_dir, key).context("更新失败")?;                
//             }
//             _ => println!("未知的命令: {}", args[1]), // 处理其他值
//         }
//     } else {
//         // 参数数量不对时给出用法提示
//         println!("用法: {} <1|2> <路径> <密码>", args[0]);
//     }

//     Ok(())
// }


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