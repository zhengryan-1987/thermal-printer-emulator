// Only the selected hardware ID family is eligible for the generic interface fallback.
pub fn identity(path: &str) -> Option<&str> {
    let mut parts = path.split('#');
    if !parts.next()?.eq_ignore_ascii_case(r"\\?\usb")
        || !parts.next()?.eq_ignore_ascii_case("vid_6868&pid_0200")
    {
        return None;
    }
    parts.next().filter(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_physical_instance_across_interface_classes() {
        let path = r"\\?\usb#vid_6868&pid_0200#000000005116#{a5dcbf10-6530-11d2-901f-00c04fb951ed}";
        let print =
            r"\\?\USB#VID_6868&PID_0200#000000005116#{28d78fad-5a12-11d1-ae5b-0000f803a8c2}";
        assert_eq!(identity(path), Some("000000005116"));
        assert_eq!(identity(path), identity(print));
        assert_ne!(identity(path), identity(&print.replace("5116", "5117")));
        assert_eq!(identity(&path.replace("0200", "0201")), None);
        assert_eq!(identity(&path.replace("6868", "6869")), None);
    }
}
