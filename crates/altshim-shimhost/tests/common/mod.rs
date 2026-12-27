// Windows Defender briefly locks freshly-linked exes (os error 32, sharing
// violation); retry copies instead of failing the suite.
#[allow(dead_code)]
pub fn copy_retry(src: &std::path::Path, dst: &std::path::Path) {
    for i in 0..10 {
        match std::fs::copy(src, dst) {
            Ok(_) => return,
            Err(e) if e.raw_os_error() == Some(32) && i < 9 => {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Err(e) => panic!("copy {src:?} -> {dst:?}: {e}"),
        }
    }
}
