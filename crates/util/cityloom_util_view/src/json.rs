/// `v` as the JSON a page script reads.
pub fn serialize<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).expect("view serialises")
}
