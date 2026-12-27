pub fn crate_identity() -> &'static str {
    env!("CARGO_PKG_NAME")
}

#[cfg(test)]
mod tests {
    #[test]
    fn identity_is_present() {
        assert_eq!(super::crate_identity(), "altshim-common");
    }
}
