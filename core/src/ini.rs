//! INI 读写（`CIniHelper` 的 Rust 实现）。
//!
//! 逐函数对照 C++ 原版移植：查找/替换规则、字符串引号与 `$` 剥离、
//! 数组与字符串列表的序列化格式、UTF-8(BOM)/ANSI 编码切换、以及
//! Windows 下 `ofstream` 文本模式写出 CRLF 的行为都保持一致。

use std::fs;
use std::path::Path;

use crate::util::{atoi_c, decode_file_bytes, encode_str, normalize};

/// 写入与读取 ini 字符串时用于包裹的字符（C++ 中的 `DEF_CH`）。
pub const DEF_CH: char = '"';

#[derive(Debug, Clone)]
pub struct IniFile {
    pub file_path: String,
    /// 内部统一使用 `\n` 换行。
    pub content: String,
    pub save_as_utf8: bool,
}

impl Default for IniFile {
    fn default() -> Self {
        Self {
            file_path: String::new(),
            content: String::new(),
            save_as_utf8: true,
        }
    }
}

fn normalize_line_endings(s: &str) -> String {
    if s.contains("\r\n") {
        s.replace("\r\n", "\n")
    } else {
        s.to_string()
    }
}

impl IniFile {
    pub fn new(file_path: &str) -> Self {
        Self {
            file_path: file_path.to_string(),
            ..Default::default()
        }
    }

    /// 对应 C++ `CIniHelper(const wstring& file_path, bool force_utf8 = false)`。
    pub fn from_file(file_path: &str, force_utf8: bool) -> Self {
        let mut ini = Self::new(file_path);
        let Ok(bytes) = fs::read(file_path) else {
            return ini;
        };
        let mut decoded = decode_file_bytes(&bytes, force_utf8);
        decoded = normalize_line_endings(&decoded);
        if !decoded.is_empty() && !decoded.ends_with('\n') {
            decoded.push('\n');
        }
        ini.content = decoded;
        ini
    }

    /// 从内存文本创建（对应 `FromDirectString`）。
    pub fn from_content(content: &str) -> Self {
        Self {
            content: normalize_line_endings(content),
            ..Default::default()
        }
    }

    pub fn set_save_as_utf8(&mut self, utf8: bool) {
        self.save_as_utf8 = utf8;
    }

    pub fn set_file_path(&mut self, path: &str) {
        self.file_path = path.to_string();
    }

    // ------------------------------------------------------------------
    // 内部查找
    // ------------------------------------------------------------------

    fn find(&self, needle: &str, from: usize) -> Option<usize> {
        if from > self.content.len() {
            return None;
        }
        self.content[from..].find(needle).map(|i| i + from)
    }

    fn section_end(&self, app_pos: usize) -> Option<usize> {
        // 找下一个 "[section]" 的 '[' 位置
        self.find("\n[", app_pos + 2).map(|i| i + 1)
    }

    fn find_key(&self, app_pos: usize, key: &str) -> Option<usize> {
        let end = self.section_end(app_pos);
        let mut found: Option<usize> = None;
        let needle_space = format!("\n{} ", key);
        if let Some(p) = self.find(&needle_space, app_pos) {
            found = Some(p);
        }
        let needle_eq = format!("\n{}=", key);
        let p_eq = self.find(&needle_eq, app_pos);
        // C++：如果找不到 "key " 或者找到的位置 >= section_end，则尝试 "key="
        let need_eq = match (found, end) {
            (None, _) => true,
            (Some(_), Some(e)) => found.unwrap() >= e,
            (Some(_), None) => false,
        };
        if need_eq {
            found = match p_eq {
                Some(p) => {
                    if let Some(e) = end {
                        if p >= e {
                            None
                        } else {
                            Some(p)
                        }
                    } else {
                        Some(p)
                    }
                }
                None => None,
            };
        } else if let Some(e) = end {
            if found.unwrap() >= e {
                found = None;
            }
        }
        found
    }

    /// 供 FFI 使用的原始值读取（不剥离引号/`$`）。
    pub fn get_raw_public(&self, app: &str, key: &str) -> Option<String> {
        self.get_raw(app, key)
    }

    /// 供 FFI 使用的原始写入（不做引号包裹）。
    pub fn write_raw_public(&mut self, app: &str, key: &str, value: &str) {
        self.write_raw(app, key, value);
    }

    fn get_raw(&self, app: &str, key: &str) -> Option<String> {
        let app_str = format!("[{}]", app);
        let app_pos = self.find(&app_str, 0)?;
        let key_pos = self.find_key(app_pos, key)?;
        let line_end = self.find("\n", key_pos + 2).unwrap_or(self.content.len());
        let eq_pos = self.find("=", key_pos + 2);
        let str_pos = match eq_pos {
            Some(p) if p <= line_end => p + 1,
            _ => return None,
        };
        let str_end = self.find("\n", str_pos).unwrap_or(self.content.len());
        if str_pos > str_end {
            return None;
        }
        Some(normalize(&self.content[str_pos..str_end]))
    }

    fn write_raw(&mut self, app: &str, key: &str, value: &str) {
        let app_str = format!("[{}]", app);
        let app_pos = match self.find(&app_str, 0) {
            Some(p) => p,
            None => {
                if !self.content.is_empty() && !self.content.ends_with('\n') {
                    self.content.push('\n');
                }
                let pos = self.content.len();
                self.content.push_str(&app_str);
                self.content.push('\n');
                pos
            }
        };
        let section_end = self.section_end(app_pos);

        let needle_space = format!("\n{} ", key);
        let needle_eq = format!("\n{}=", key);
        let mut key_pos = self.find(&needle_space, app_pos);
        let p_eq = self.find(&needle_eq, app_pos);
        // 与 _GetString 相同的判定：找不到 "key " 或越过 section_end 时使用 "key="
        let need_eq = match (key_pos, section_end) {
            (None, _) => true,
            (Some(p), Some(e)) => p >= e,
            (Some(_), None) => false,
        };
        if need_eq {
            key_pos = match p_eq {
                Some(p) => match section_end {
                    Some(e) if p >= e => None,
                    _ => Some(p),
                },
                None => None,
            };
        } else if let (Some(p), Some(e)) = (key_pos, section_end) {
            if p >= e {
                key_pos = None;
            }
        }

        match key_pos {
            None => {
                let line = format!("{} = {}\n", key, value);
                match section_end {
                    Some(end) => {
                        if end <= self.content.len() {
                            self.content.insert_str(end, &line);
                        } else {
                            self.content.push_str(&line);
                        }
                    }
                    None => self.content.push_str(&line),
                }
            }
            Some(kp) => {
                let line_end = self.find("\n", kp + 2).unwrap_or(self.content.len());
                let eq = self.find("=", kp + 2);
                let str_pos = match eq {
                    Some(p) if p <= line_end => p + 1,
                    _ => {
                        let insert_pos = kp + key.len() + 1;
                        if insert_pos <= self.content.len() {
                            self.content.insert_str(insert_pos, " =");
                        }
                        kp + key.len() + 2
                    }
                };
                let str_end = self.find("\n", str_pos).unwrap_or(self.content.len());
                let replacement = format!(" {}", value);
                self.content.replace_range(str_pos..str_end, &replacement);
            }
        }
    }

    // ------------------------------------------------------------------
    // 公共 API（与 CIniHelper 对齐）
    // ------------------------------------------------------------------

    pub fn write_string(&mut self, app: &str, key: &str, value: &str) {
        let write_str = if !value.is_empty() && (value.starts_with(' ') || value.ends_with(' ')) {
            format!("{}{}{}", DEF_CH, value, DEF_CH)
        } else {
            value.to_string()
        };
        self.write_raw(app, key, &write_str);
    }

    pub fn get_string(&self, app: &str, key: &str, default_str: &str) -> String {
        let mut s = self.get_raw(app, key).unwrap_or_else(|| default_str.to_string());
        if s.starts_with('$') || s.starts_with(DEF_CH) {
            s.remove(0);
        }
        if s.ends_with('$') || s.ends_with(DEF_CH) {
            s.pop();
        }
        s
    }

    /// 返回 `(是否找到, 值)`。
    pub fn try_get_string(&self, app: &str, key: &str, default_str: &str) -> (bool, String) {
        let found = self.get_raw(app, key).is_some();
        (found, self.get_string(app, key, default_str))
    }

    pub fn write_int(&mut self, app: &str, key: &str, value: i32) {
        self.write_raw(app, key, &value.to_string());
    }

    pub fn get_int(&self, app: &str, key: &str, default_value: i32) -> i32 {
        let s = self
            .get_raw(app, key)
            .unwrap_or_else(|| default_value.to_string());
        atoi_c(&s)
    }

    pub fn write_bool(&mut self, app: &str, key: &str, value: bool) {
        self.write_raw(app, key, if value { "true" } else { "false" });
    }

    pub fn get_bool(&self, app: &str, key: &str, default_value: bool) -> bool {
        let s = self
            .get_raw(app, key)
            .unwrap_or_else(|| default_value.to_string());
        if s == "true" {
            true
        } else if s == "false" {
            false
        } else {
            atoi_c(&s) != 0
        }
    }

    pub fn write_int_array(&mut self, app: &str, key: &str, values: &[i32]) {
        let mut s = String::new();
        for v in values {
            s.push_str(&format!("{},", v));
        }
        self.write_raw(app, key, &s);
    }

    pub fn get_int_array(&self, app: &str, key: &str, size: usize, default_value: i32) -> Vec<i32> {
        let raw = self
            .get_raw(app, key)
            .unwrap_or_else(|| default_value.to_string());
        let split = string_split_trimmed(&raw, ',');
        let mut values = vec![default_value; size];
        for i in 0..size {
            if i < split.len() {
                values[i] = atoi_c(&split[i]);
            } else if i > 0 {
                values[i] = values[i - 1];
            } else {
                values[i] = default_value;
            }
        }
        values
    }

    pub fn write_bool_array(&mut self, app: &str, key: &str, values: &[bool]) {
        let mut value: i32 = 0;
        for (i, v) in values.iter().enumerate() {
            if *v {
                value |= 1 << i;
            }
        }
        self.write_int(app, key, value);
    }

    pub fn get_bool_array(&self, app: &str, key: &str, size: usize) -> Vec<bool> {
        let value = self.get_int(app, key, 0);
        (0..size).map(|i| (value >> i) % 2 != 0).collect()
    }

    pub fn write_string_list(&mut self, app: &str, key: &str, values: &[String]) {
        let joined = Self::merge_string_list(values);
        self.write_raw(app, key, &joined);
    }

    pub fn get_string_list(&self, app: &str, key: &str, default_value: &[String]) -> Vec<String> {
        let default_joined = Self::merge_string_list(default_value);
        let raw = self.get_raw(app, key).unwrap_or(default_joined);
        let mut values = string_split_by(&raw, "\",\"");
        if !values.is_empty() {
            if let Some(first) = values.first_mut() {
                if !first.is_empty() {
                    first.remove(0);
                }
            }
            if let Some(last) = values.last_mut() {
                if !last.is_empty() {
                    last.pop();
                }
            }
        }
        values
    }

    pub fn merge_string_list(values: &[String]) -> String {
        let mut out = String::new();
        for (i, v) in values.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push(DEF_CH);
            out.push_str(v);
            out.push(DEF_CH);
        }
        out
    }

    pub fn get_all_app_name(&self, prefix: &str) -> Vec<String> {
        let mut list = Vec::new();
        let needle = format!("\n[{}", prefix);
        let mut pos = 0usize;
        while let Some(p) = self.find(&needle, pos) {
            if let Some(end_offset) = self.content[p + 1..].find(']') {
                let end = p + 1 + end_offset;
                let start = p + 1 + 1 + prefix.len();
                if start <= end {
                    list.push(self.content[start..end].to_string());
                }
                pos = end + 1;
            } else {
                break;
            }
        }
        list
    }

    pub fn get_all_key_values(&self, app: &str) -> Vec<(String, String)> {
        let mut result = Vec::new();
        let app_str = format!("[{}]", app);
        let Some(app_pos) = self.find(&app_str, 0) else {
            return result;
        };
        let app_end_pos = match self.find("\n[", app_pos + 2) {
            Some(p) => p + 1,
            None => self.content.len(),
        };
        let section = &self.content[app_pos..app_end_pos.max(app_pos)];
        for line in string_split_by(section, "\n") {
            if line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            let Some(eq) = line.find('=') else {
                continue;
            };
            let mut key = normalize(&line[..eq]);
            let mut value = normalize(&line[eq + 1..]);
            if !key.is_empty() && !value.is_empty() {
                if value.starts_with('"') && value.ends_with('"') && value.len() >= 2 {
                    value = value[1..value.len() - 1].to_string();
                }
                value = unescape_string(&value);
                result.push((key, value));
            }
        }
        result
    }

    pub fn remove_section(&mut self, app: &str) -> bool {
        if app.is_empty() {
            return false;
        }
        let app_str = format!("[{}]", app);
        let Some(app_pos) = self.find(&app_str, 0) else {
            return false;
        };
        let end = match self.find("\n[", app_pos + 2) {
            Some(p) => p + 1,
            None => self.content.len(),
        };
        if end < app_pos {
            return false;
        }
        self.content.replace_range(app_pos..end, "");
        true
    }

    pub fn save(&self) -> bool {
        if self.file_path.is_empty() {
            return false;
        }
        let mut bytes = encode_str(&self.content, self.save_as_utf8);
        if self.save_as_utf8 {
            let mut with_bom = Vec::with_capacity(bytes.len() + 3);
            with_bom.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            with_bom.append(&mut bytes);
            bytes = with_bom;
        }
        // 兼容 ofstream 文本模式：Windows 下把 '\n' 转成 "\r\n"
        #[cfg(windows)]
        let bytes = {
            let mut out = Vec::with_capacity(bytes.len() + bytes.len() / 16);
            for b in bytes {
                if b == b'\n' {
                    out.push(b'\r');
                }
                out.push(b);
            }
            out
        };
        // 确保目标目录存在由调用方负责；这里直接写文件
        match fs::File::create(Path::new(&self.file_path)) {
            Ok(mut f) => {
                use std::io::Write;
                f.write_all(&bytes).is_ok()
            }
            Err(_) => false,
        }
    }
}

/// 对应 C++ `CIniHelper::UnEscapeString`。
pub fn unescape_string(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut escape = false;
    let chars: Vec<char> = input.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if escape {
            match ch {
                'n' => result.push('\n'),
                'r' => result.push('\r'),
                't' => result.push('\t'),
                '"' => result.push('"'),
                ';' => result.push(';'),
                '#' => result.push('#'),
                '\\' => result.push('\\'),
                other => {
                    result.push('\\');
                    result.push(other);
                }
            }
            escape = false;
        } else if ch == '\\' {
            escape = true;
        } else if i > 0 && ch == '"' && chars[i - 1] == '"' {
            continue;
        } else {
            result.push(ch);
        }
    }
    result
}

fn string_split_by(s: &str, sep: &str) -> Vec<String> {
    // 对应 CCommon::StringSplit(str, sep, results)（skip_empty = true, trim = true）
    let mut results = Vec::new();
    let mut last = 0usize;
    loop {
        let found = s[last..].find(sep);
        let end = match found {
            Some(i) => last + i,
            None => s.len(),
        };
        let piece = normalize(&s[last..end]);
        if !piece.is_empty() {
            results.push(piece);
        }
        match found {
            Some(i) => last = last + i + sep.len(),
            None => break,
        }
    }
    results
}

fn string_split_trimmed(s: &str, sep: char) -> Vec<String> {
    let mut results = Vec::new();
    for piece in s.split(sep) {
        let t = normalize(piece);
        if !t.is_empty() {
            results.push(t);
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ini_from(text: &str) -> IniFile {
        IniFile::from_content(text)
    }

    #[test]
    fn get_string_strips_quotes_and_dollars() {
        let ini = ini_from("[sec]\nkey = \"hello\"\nkey2 = $world$\nkey3 = plain\n");
        assert_eq!(ini.get_string("sec", "key", ""), "hello");
        assert_eq!(ini.get_string("sec", "key2", ""), "world");
        assert_eq!(ini.get_string("sec", "key3", ""), "plain");
        assert_eq!(ini.get_string("sec", "missing", "def"), "def");
        assert_eq!(ini.get_string("nosec", "key", "def"), "def");
    }

    #[test]
    fn write_string_updates_existing_key_in_place() {
        let mut ini = ini_from("[sec]\nfoo = old\nbar = 1\n");
        ini.write_string("sec", "foo", "new");
        assert!(ini.content.contains("foo = new"));
        assert!(ini.content.contains("bar = 1"));
    }

    #[test]
    fn write_creates_missing_section_and_key() {
        let mut ini = ini_from("[a]\nx = 1\n[b]\ny = 2\n");
        ini.write_int("a", "z", 9);
        assert!(ini.content.contains("[a]\nx = 1\nz = 9\n[b]\ny = 2"));
        ini.write_string("c", "k", "v");
        assert!(ini.content.starts_with("[a]\nx = 1\nz = 9\n[b]\ny = 2\n[c]\nk = v\n"));
    }

    #[test]
    fn quotes_strings_with_surrounding_spaces() {
        let mut ini = ini_from("");
        ini.write_string("s", "k", " padded ");
        assert!(ini.get_raw("s", "k").unwrap().contains("\" padded \""));
        assert_eq!(ini.get_string("s", "k", ""), " padded ");
    }

    #[test]
    fn int_bool_and_arrays() {
        let mut ini = ini_from("");
        ini.write_int("s", "i", -42);
        assert_eq!(ini.get_int("s", "i", 0), -42);
        ini.write_bool("s", "b", true);
        assert!(ini.get_bool("s", "b", false));
        ini.write_bool("s", "b2", false);
        assert!(!ini.get_bool("s", "b2", true));
        ini.write_int_array("s", "arr", &[1, 2, 3]);
        assert!(ini.content.contains("arr = 1,2,3,"));
        assert_eq!(ini.get_int_array("s", "arr", 5, 0), vec![1, 2, 3, 3, 3]);
        ini.write_bool_array("s", "flags", &[true, false, true]);
        assert_eq!(ini.get_int("s", "flags", 0), 5);
        assert_eq!(ini.get_bool_array("s", "flags", 3), vec![true, false, true]);
    }

    #[test]
    fn string_list_roundtrip() {
        let mut ini = ini_from("");
        ini.write_string_list("s", "list", &["a".into(), "b c".into()]);
        assert!(ini.content.contains("list = \"a\",\"b c\""));
        assert_eq!(ini.get_string_list("s", "list", &[]), vec!["a", "b c"]);
        assert_eq!(
            ini.get_string_list("s", "missing", &["x".into(), "y".into()]),
            vec!["x", "y"]
        );
    }

    #[test]
    fn app_names_key_values_and_remove_section() {
        let ini = ini_from("[config]\nmode = 1\n[skin_a]\nx = 1\n; comment\n# c2\nq = \"a\\nb\"\n[skin_b]\ny = 2\n[other]\nz = 3\n");
        assert_eq!(ini.get_all_app_name("skin_"), vec!["a", "b"]);
        let kv = ini.get_all_key_values("skin_a");
        assert_eq!(kv[0], ("x".to_string(), "1".to_string()));
        assert_eq!(kv[1], ("q".to_string(), "a\nb".to_string()));
        let mut ini2 = ini.clone();
        assert!(ini2.remove_section("skin_a"));
        assert!(!ini2.content.contains("skin_a"));
        assert!(ini2.content.contains("[skin_b]"));
        assert!(!ini2.remove_section(""));
    }

    #[test]
    fn save_and_reload_utf8_bom_or_ansi() {
        let dir = std::env::temp_dir().join("tm_core_ini_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.ini");
        let path_str = path.to_string_lossy().into_owned();
        let _ = fs::remove_file(&path);

        let mut ini = ini_from("[s]\nk = 中文\n");
        ini.set_file_path(&path_str);
        ini.set_save_as_utf8(true);
        assert!(ini.save());
        let bytes = fs::read(&path).unwrap();
        assert_eq!(&bytes[..3], &[0xEF, 0xBB, 0xBF]);

        let loaded = IniFile::from_file(&path_str, false);
        assert_eq!(loaded.get_string("s", "k", ""), "中文");
        assert_eq!(loaded.content, "[s]\nk = 中文\n");
    }
}
