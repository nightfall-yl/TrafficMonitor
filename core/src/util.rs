//! 字符串编码与宽字符互转工具。
//!
//! Windows 下标沿 C++ 版 `CCommon::StrToUnicode` / `UnicodeToStr` 的行为：
//! ANSI 使用 `CP_ACP`，UTF-8 使用 `CP_UTF8`；非 Windows 平台（单元测试/交叉检查）
//! 按 UTF-8 无损/有损处理。

/// 把 UTF-16 指针（以 0 结尾）转换为 Rust `String`。
///
/// # Safety
/// `ptr` 必须为 null 或指向以 0 结尾的合法 UTF-16 缓冲区。
pub unsafe fn from_wide_ptr(ptr: *const u16) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(ptr, len);
    Some(String::from_utf16_lossy(slice))
}

/// 把 UTF-16 指针（以 0 结尾）转换为 `Option<String>`，空指针返回空串。
///
/// # Safety
/// 同 [`from_wide_ptr`]。
pub unsafe fn from_wide_ptr_or_empty(ptr: *const u16) -> String {
    from_wide_ptr(ptr).unwrap_or_default()
}

/// 把 Rust 字符串转换为以 0 结尾的 UTF-16 缓冲区（用于一次性 FFI 调用，不泄漏）。
pub fn to_wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

/// 把 Rust 字符串转换为以 0 结尾的 UTF-16 缓冲区并泄漏所有权，供 C 侧释放。
pub fn to_wide_leak(s: &str) -> *mut u16 {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    let boxed = v.into_boxed_slice();
    let ptr = boxed.as_ptr() as *mut u16;
    std::mem::forget(boxed);
    ptr
}

/// 释放由本库分配的 UTF-16 字符串。
///
/// # Safety
/// `ptr` 必须为先前由本库返回的指针，且只能释放一次。
pub unsafe fn free_wide(ptr: *mut u16) {
    if ptr.is_null() {
        return;
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    // to_wide_leak 分配的切片长度包含结尾的 0
    let slice = std::slice::from_raw_parts_mut(ptr, len + 1);
    drop(Box::from_raw(slice as *mut [u16]));
}

fn is_utf8_bom(bytes: &[u8]) -> bool {
    bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF
}

/// 按 C++ `CCommon::StrToUnicode(str, utf8)` 的语义解码字节串。
///
/// - `utf8 == true`：按 UTF-8 解码（忽略非法字节）。
/// - `utf8 == false`：Windows 下按 ANSI（`CP_ACP`）解码，其它平台按 UTF-8 解码。
pub fn decode_str(bytes: &[u8], utf8: bool) -> String {
    #[cfg(windows)]
    {
        let (code_page, _) = if utf8 { (65001u32, ()) } else { (0u32, ()) }; // 65001 = CP_UTF8, 0 = CP_ACP
        decode_win_code_page(bytes, code_page)
    }
    #[cfg(not(windows))]
    {
        let _ = utf8;
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// 按 C++ `CCommon::UnicodeToStr(wstr, utf8)` 的语义编码字符串。
///
/// - `utf8 == true`：输出 UTF-8。
/// - `utf8 == false`：Windows 下输出 ANSI（`CP_ACP`）编码，其它平台输出 UTF-8。
pub fn encode_str(s: &str, utf8: bool) -> Vec<u8> {
    #[cfg(windows)]
    {
        let code_page = if utf8 { 65001u32 } else { 0u32 };
        encode_win_code_page(s, code_page)
    }
    #[cfg(not(windows))]
    {
        let _ = utf8;
        s.as_bytes().to_vec()
    }
}

/// 读取 UTF-8 BOM 判定与解码逻辑（供 INI 等文件复用）。
pub fn decode_file_bytes(bytes: &[u8], force_utf8: bool) -> String {
    let (is_utf8, body) = if is_utf8_bom(bytes) {
        (true, &bytes[3..])
    } else if force_utf8 {
        (true, bytes)
    } else {
        (false, bytes)
    };
    decode_str(body, is_utf8)
}

#[cfg(windows)]
fn decode_win_code_page(bytes: &[u8], code_page: u32) -> String {
    use windows_sys::Win32::Globalization::MultiByteToWideChar;
    if bytes.is_empty() {
        return String::new();
    }
    unsafe {
        let len = MultiByteToWideChar(
            code_page,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            std::ptr::null_mut(),
            0,
        );
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize];
        let written = MultiByteToWideChar(
            code_page,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            buf.as_mut_ptr(),
            len,
        );
        buf.truncate(written.max(0) as usize);
        String::from_utf16_lossy(&buf)
    }
}

#[cfg(windows)]
fn encode_win_code_page(s: &str, code_page: u32) -> Vec<u8> {
    use windows_sys::Win32::Globalization::WideCharToMultiByte;
    if s.is_empty() {
        return Vec::new();
    }
    let wide: Vec<u16> = s.encode_utf16().collect();
    unsafe {
        let len = WideCharToMultiByte(
            code_page,
            0,
            wide.as_ptr(),
            wide.len() as i32,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        if len <= 0 {
            return Vec::new();
        }
        let mut buf = vec![0u8; len as usize];
        let written = WideCharToMultiByte(
            code_page,
            0,
            wide.as_ptr(),
            wide.len() as i32,
            buf.as_mut_ptr(),
            len,
            std::ptr::null(),
            std::ptr::null_mut(),
        );
        buf.truncate(written.max(0) as usize);
        buf
    }
}

/// 模拟 C `atoi`：跳过前导空白，读取可选符号与连续数字，无数字返回 0。
pub fn atoi_c(s: &str) -> i32 {
    let b = s.as_bytes();
    let mut i = 0usize;
    while i < b.len() && (b[i] == b' ' || (b[i] >= 9 && b[i] <= 13)) {
        i += 1;
    }
    let mut sign = 1i64;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        if b[i] == b'-' {
            sign = -1;
        }
        i += 1;
    }
    let mut value = 0i64;
    while i < b.len() && b[i].is_ascii_digit() {
        value = value.saturating_mul(10).saturating_add((b[i] - b'0') as i64);
        i += 1;
    }
    (sign * value).clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

/// 模拟 C `atoll` / `_wtoi64`。
pub fn atoll_c(s: &str) -> i64 {
    let b = s.as_bytes();
    let mut i = 0usize;
    while i < b.len() && (b[i] == b' ' || (b[i] >= 9 && b[i] <= 13)) {
        i += 1;
    }
    let mut sign = 1i64;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        if b[i] == b'-' {
            sign = -1;
        }
        i += 1;
    }
    let mut value = 0i64;
    while i < b.len() && b[i].is_ascii_digit() {
        value = value.saturating_mul(10).saturating_add((b[i] - b'0') as i64);
        i += 1;
    }
    sign * value
}

/// `CCommon::StringNormalize`：去掉首尾 ASCII 控制字符/空格（字符编码 0..=32）。
pub fn normalize(s: &str) -> String {
    s.trim_matches(|c: char| (c as u32) <= 32).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atoi_matches_c_semantics() {
        assert_eq!(atoi_c("123abc"), 123);
        assert_eq!(atoi_c("  -45"), -45);
        assert_eq!(atoi_c("abc"), 0);
        assert_eq!(atoll_c("1844674407370955"), 1844674407370955);
    }

    #[test]
    fn normalize_trims_control_and_space() {
        assert_eq!(normalize(" \t ab c \r\n"), "ab c");
        assert_eq!(normalize("   "), "");
    }
}
