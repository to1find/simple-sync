
// use std::fs::{self};
// use std::path::{Path};


mod compress;
use compress::{form_sync, update_all, get_key};




fn main() {
    // Hardcoded root directory for the current phase as specified in needs.md
    let root = "概率统计";
    let password = "我喜欢你";
    let key = get_key(password);
    
    // // For demonstration, let's create it if it doesn't exist, and add a test file
    // if !Path::new(root).exists() {
    //     fs::create_dir_all(Path::new(root).join("note1/note3")).unwrap();
    //     fs::write(Path::new(root).join("note1/note3/hello.md"), "Hello World").unwrap();
    // }

    if let Err(e) = form_sync(root, &key) {
        eprintln!("Error processing directory: {}", e);
    }

    println!("sync finished");
    
    // decompress
    if let Err(e) = update_all(root, &key) {
        eprintln!("Error processing directory: {}", e);
    }

    println!("updata finished");

}

// #[cfg(test)]
// mod tests {
//     use super::*;

//     #[test]
//     fn test_f_reversible() {
//         let original = "note1";
//         let obf = f(original);
//         let recovered = f_inv(&obf).unwrap();
//         assert_eq!(original, recovered);

//         let original = "hello.md";
//         let obf = f(original);
//         let recovered = f_inv(&obf).unwrap();
//         assert_eq!(original, recovered);
        
//         // Ensure no slashes
//         assert!(!obf.contains('/'));
//         assert!(!obf.contains('+'));
//     }
// }
