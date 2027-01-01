//! 历史流量记录与文件读写（`CHistoryTrafficFile` 的 Rust 实现）。
//!
//! 行为与 C++ 原版保持一致：
//! - 文件第一行为 `lines: "<总记录数>"`，第二行为今天的记录，之后为历史记录；
//! - 记录行格式：`YYYY/MM/DD 上传KB/下载KB` 或 `YYYY/MM/DD 合计KB`（`mixed` 模式）；
//! - 所有日期比较、去重合并、未来日期清理、今天记录迁移逻辑与原版一一对应。

use std::fs;
use std::io::Write;
use std::path::PathBuf;

use crate::util::atoll_c;

/// 对应 C++ `HistoryTraffic`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HistoryTraffic {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub up_kbytes: u64,
    pub down_kbytes: u64,
    pub mixed: bool,
}

impl HistoryTraffic {
    #[inline]
    pub fn kbytes(&self) -> u64 {
        self.up_kbytes.wrapping_add(self.down_kbytes)
    }

    #[inline]
    pub fn date_equal(a: &Self, b: &Self) -> bool {
        a.year == b.year && a.month == b.month && a.day == b.day
    }

    #[inline]
    pub fn date_greater(a: &Self, b: &Self) -> bool {
        if a.year != b.year {
            a.year > b.year
        } else if a.month != b.month {
            a.month > b.month
        } else if a.day != b.day {
            a.day > b.day
        } else {
            false
        }
    }
}

fn date_desc(a: &HistoryTraffic, b: &HistoryTraffic) -> std::cmp::Ordering {
    if HistoryTraffic::date_greater(a, b) {
        std::cmp::Ordering::Less
    } else if HistoryTraffic::date_greater(b, a) {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

/// 与 `ofstream` 文本模式在 Windows 下写出 `\r\n` 的行为一致。
#[cfg(windows)]
const NEWLINE: &str = "\r\n";
#[cfg(not(windows))]
const NEWLINE: &str = "\n";

/// 获取当前本地日期 `(year, month, day)`。
pub fn local_today() -> (i32, i32, i32) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        let mut st: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut st) };
        (st.wYear as i32, st.wMonth as i32, st.wDay as i32)
    }
    #[cfg(not(windows))]
    {
        // SAFETY: localtime_r 写入调用方提供的结构体，线程安全。
        unsafe {
            let now = libc::time(std::ptr::null_mut());
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&now, &mut tm);
            (
                tm.tm_year + 1900,
                tm.tm_mon + 1,
                tm.tm_mday,
            )
        }
    }
}

/// 读取文本文件；非 UTF-8 字节按替换字符处理，不因个别脏字节让整份历史失效。
fn read_text_lossy(path: &str) -> Option<String> {
    fs::read(path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// 对应 C 的 `atoll`：跳过前导空白，可带正负号，读到非数字为止。
/// 直接作用于字节，避免对非 ASCII 行做字符串切片时 panic。
fn parse_int_bytes(bytes: &[u8]) -> i64 {
    let mut i = 0usize;
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    let mut sign = 1i64;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        if bytes[i] == b'-' {
            sign = -1;
        }
        i += 1;
    }
    let mut value = 0i64;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        value = value
            .wrapping_mul(10)
            .wrapping_add((bytes[i] - b'0') as i64);
        i += 1;
    }
    value.wrapping_mul(sign)
}

/// 对应 C++ `CHistoryTrafficFile`。
#[derive(Debug, Clone)]
pub struct HistoryTrafficFile {
    pub file_path: String,
    pub today_traffic: HistoryTraffic,
    pub history_traffics: Vec<HistoryTraffic>, // 按日期从大到小排序
    pub traffics_cache: Vec<HistoryTraffic>,   // today + history
    pub cache_dirty: bool,
    pub today_up_traffic: i64,
    pub today_down_traffic: i64,
    pub size: usize,
}

impl HistoryTrafficFile {
    pub fn new(file_path: &str) -> Self {
        Self {
            file_path: file_path.to_string(),
            today_traffic: HistoryTraffic::default(),
            history_traffics: Vec::new(),
            traffics_cache: Vec::new(),
            cache_dirty: true,
            today_up_traffic: 0,
            today_down_traffic: 0,
            size: 0,
        }
    }

    pub fn create_today_traffic() -> HistoryTraffic {
        let (year, month, day) = local_today();
        HistoryTraffic {
            year,
            month,
            day,
            up_kbytes: 0,
            down_kbytes: 0,
            mixed: false,
        }
    }

    fn is_today_record(&self) -> bool {
        let (year, month, day) = local_today();
        self.today_traffic.year == year
            && self.today_traffic.month == month
            && self.today_traffic.day == day
    }

    fn invalidate_cache(&mut self) {
        self.cache_dirty = true;
    }

    pub fn update_cache(&mut self) {
        self.traffics_cache.clear();
        self.traffics_cache.push(self.today_traffic);
        self.traffics_cache
            .extend(self.history_traffics.iter().copied());
        self.cache_dirty = false;
    }

    /// 调用方需要完整列表时使用；返回前自动刷新缓存。
    pub fn traffics(&mut self) -> &[HistoryTraffic] {
        if self.cache_dirty {
            self.update_cache();
        }
        &self.traffics_cache
    }

    /// 直接修改今天的上传/下载 KB 数（对应 C++ 中 `GetTodayTraffic().up_kBytes = ...`）。
    pub fn set_today_kbytes(&mut self, up_kbytes: u64, down_kbytes: u64) {
        self.today_traffic.up_kbytes = up_kbytes;
        self.today_traffic.down_kbytes = down_kbytes;
        self.invalidate_cache();
    }

    fn write_traffic_record(buf: &mut String, traffic: &HistoryTraffic) {
        if traffic.mixed {
            buf.push_str(&format!(
                "{:04}/{:02}/{:02} {}{}",
                traffic.year, traffic.month, traffic.day, traffic.down_kbytes, NEWLINE
            ));
        } else {
            buf.push_str(&format!(
                "{:04}/{:02}/{:02} {}/{}{}",
                traffic.year,
                traffic.month,
                traffic.day,
                traffic.up_kbytes,
                traffic.down_kbytes,
                NEWLINE
            ));
        }
    }

    fn lines_header(&self) -> String {
        let total_size = 1 + self.history_traffics.len();
        format!("lines: \"{}\"{}", total_size as u32, NEWLINE)
    }

    fn write_file_all(&self, content: &str) -> bool {
        let path = PathBuf::from(&self.file_path);
        match fs::File::create(path) {
            Ok(mut file) => file.write_all(content.as_bytes()).is_ok(),
            Err(_) => false,
        }
    }

    pub fn save(&self) {
        let mut buf = String::new();
        buf.push_str(&self.lines_header());
        Self::write_traffic_record(&mut buf, &self.today_traffic);
        for record in &self.history_traffics {
            Self::write_traffic_record(&mut buf, record);
        }
        let _ = self.write_file_all(&buf);
    }

    pub fn save_today_only(&self) {
        if !self.is_today_record() {
            self.save();
            return;
        }
        if !PathBuf::from(&self.file_path).exists() {
            self.save();
            return;
        }
        // 读取第 3 行及之后的内容，原样保留
        let mut rest = String::new();
        if let Some(content) = read_text_lossy(&self.file_path) {
            for (index, line) in content.lines().enumerate() {
                if index >= 2 {
                    rest.push_str(line);
                    rest.push_str(NEWLINE);
                }
            }
        }
        let mut buf = String::new();
        buf.push_str(&self.lines_header());
        Self::write_traffic_record(&mut buf, &self.today_traffic);
        buf.push_str(&rest);
        let _ = self.write_file_all(&buf);
    }

    pub fn load(&mut self) {
        self.today_traffic = HistoryTraffic::default();
        self.history_traffics.clear();
        self.invalidate_cache();

        if PathBuf::from(&self.file_path).exists() {
            if let Some(content) = read_text_lossy(&self.file_path) {
                let mut is_first_data_line = true;
                // 跳过第一行（lines:）
                for line in content.lines().skip(1) {
                    let bytes = line.as_bytes();
                    if bytes.len() < 12 {
                        continue;
                    }
                    let mut traffic = HistoryTraffic::default();
                    traffic.year = parse_int_bytes(&bytes[0..4]) as i32;
                    if !(1900..=3000).contains(&traffic.year) {
                        continue;
                    }
                    traffic.month = parse_int_bytes(&bytes[5..7]) as i32;
                    if !(1..=12).contains(&traffic.month) {
                        continue;
                    }
                    traffic.day = parse_int_bytes(&bytes[8..10]) as i32;
                    if !(1..=31).contains(&traffic.day) {
                        continue;
                    }
                    // 与 C++ 版一致：从第 12 个字节起找 '/' 判断是 上传/下载 还是 合计 模式
                    let rest = &bytes[11..];
                    match rest.iter().position(|&b| b == b'/') {
                        None => {
                            traffic.mixed = true;
                            traffic.down_kbytes = parse_int_bytes(rest) as u64;
                            traffic.up_kbytes = 0;
                        }
                        Some(sep) => {
                            traffic.mixed = false;
                            traffic.up_kbytes = parse_int_bytes(&rest[..sep]) as u64;
                            traffic.down_kbytes = parse_int_bytes(&rest[sep + 1..]) as u64;
                        }
                    }
                    if traffic.year > 0
                        && traffic.month > 0
                        && traffic.day > 0
                        && traffic.kbytes() > 0
                    {
                        if is_first_data_line {
                            self.today_traffic = traffic;
                            is_first_data_line = false;
                        } else {
                            self.history_traffics.push(traffic);
                        }
                    }
                }
            }
        }
        self.normalize_data();
    }

    pub fn load_size(&mut self) {
        if let Some(content) = read_text_lossy(&self.file_path) {
            if let Some(first_line) = content.lines().next() {
                if let Some(index) = first_line.find("lines:") {
                    if let Some(q1) = first_line[index + 6..].find('"') {
                        let start = index + 6 + q1 + 1;
                        if let Some(q2) = first_line[start..].find('"') {
                            self.size = atoll_c(&first_line[start..start + q2]) as usize;
                        }
                    }
                }
            }
        }
    }

    pub fn merge(&mut self, other: &HistoryTrafficFile, ignore_same_data: bool) {
        let today_traffic = Self::create_today_traffic();

        if HistoryTraffic::date_equal(&self.today_traffic, &other.today_traffic) {
            if ignore_same_data {
                if other.today_traffic.up_kbytes > self.today_traffic.up_kbytes {
                    self.today_traffic.up_kbytes = other.today_traffic.up_kbytes;
                }
                if other.today_traffic.down_kbytes > self.today_traffic.down_kbytes {
                    self.today_traffic.down_kbytes = other.today_traffic.down_kbytes;
                }
            } else {
                self.today_traffic.up_kbytes = self
                    .today_traffic
                    .up_kbytes
                    .wrapping_add(other.today_traffic.up_kbytes);
                self.today_traffic.down_kbytes = self
                    .today_traffic
                    .down_kbytes
                    .wrapping_add(other.today_traffic.down_kbytes);
            }
        }

        for traffic in &other.history_traffics {
            if HistoryTraffic::date_greater(traffic, &today_traffic) {
                continue;
            }
            if ignore_same_data
                && self
                    .history_traffics
                    .iter()
                    .any(|existing| HistoryTraffic::date_equal(existing, traffic))
            {
                continue;
            }
            self.history_traffics.push(*traffic);
        }

        self.normalize_data();
        self.invalidate_cache();
    }

    pub fn on_date_changed(&mut self) {
        if self.today_traffic.kbytes() > 0 {
            self.history_traffics.insert(0, self.today_traffic);
            if self.history_traffics.len() >= 2 {
                self.history_traffics
                    .sort_by(|a, b| if HistoryTraffic::date_greater(a, b) { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater });
            }
        }
        self.today_traffic = Self::create_today_traffic();
        self.today_up_traffic = 0;
        self.today_down_traffic = 0;
        self.size = 1 + self.history_traffics.len();
        self.invalidate_cache();
    }

    pub fn normalize_data(&mut self) {
        let today_traffic = Self::create_today_traffic();

        // 先对历史记录排序（按日期从大到小），再合并相同日期的记录
        if self.history_traffics.len() >= 2 {
            self.history_traffics.sort_by(date_desc);
            let mut i = 0usize;
            while i + 1 < self.history_traffics.len() {
                if HistoryTraffic::date_equal(&self.history_traffics[i], &self.history_traffics[i + 1]) {
                    let next = self.history_traffics[i + 1];
                    self.history_traffics[i].up_kbytes = self.history_traffics[i]
                        .up_kbytes
                        .wrapping_add(next.up_kbytes);
                    self.history_traffics[i].down_kbytes = self.history_traffics[i]
                        .down_kbytes
                        .wrapping_add(next.down_kbytes);
                    self.history_traffics.remove(i + 1);
                } else {
                    i += 1;
                }
            }
        }

        // 清理日期晚于当前日期的历史记录
        self.history_traffics
            .retain(|record| !HistoryTraffic::date_greater(record, &today_traffic));

        // 今天的记录日期晚于当前日期时重置
        if HistoryTraffic::date_greater(&self.today_traffic, &today_traffic) {
            self.today_traffic = today_traffic;
        }

        // 历史记录中若包含今天的记录，合并/迁移到今天记录
        if let Some(pos) = self
            .history_traffics
            .iter()
            .position(|record| HistoryTraffic::date_equal(record, &today_traffic))
        {
            let in_today = self.history_traffics[pos];
            if HistoryTraffic::date_equal(&self.today_traffic, &today_traffic) {
                self.today_traffic.up_kbytes = self
                    .today_traffic
                    .up_kbytes
                    .wrapping_add(in_today.up_kbytes);
                self.today_traffic.down_kbytes = self
                    .today_traffic
                    .down_kbytes
                    .wrapping_add(in_today.down_kbytes);
            } else {
                self.today_traffic = in_today;
            }
            self.history_traffics.remove(pos);
        } else if !HistoryTraffic::date_equal(&self.today_traffic, &today_traffic) {
            if self.today_traffic.kbytes() > 0 {
                self.history_traffics.insert(0, self.today_traffic);
                if self.history_traffics.len() >= 2 {
                    self.history_traffics.sort_by(date_desc);
                }
            }
            self.today_traffic = today_traffic;
        }

        self.today_up_traffic = (self.today_traffic.up_kbytes as i64).wrapping_mul(1024);
        self.today_down_traffic = (self.today_traffic.down_kbytes as i64).wrapping_mul(1024);
        self.today_traffic.mixed = false;
        self.size = 1 + self.history_traffics.len();
        self.invalidate_cache();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date_days_ago(days: i32) -> (i32, i32, i32) {
        let (y, m, d) = local_today();
        let mut y = y as i64;
        let mut m = m as i64;
        let mut d = d as i64 - days as i64;
        while d < 1 {
            m -= 1;
            if m < 1 {
                m = 12;
                y -= 1;
            }
            d += days_in_month(y, m);
        }
        (y as i32, m as i32, d as i32)
    }

    fn days_in_month(y: i64, m: i64) -> i64 {
        match m {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            _ => {
                if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                    29
                } else {
                    28
                }
            }
        }
    }

    fn temp_path(name: &str) -> String {
        let dir = std::env::temp_dir().join("tm_core_history_tests");
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name).to_string_lossy().into_owned()
    }

    #[test]
    fn save_and_load_roundtrip() {
        let path = temp_path("roundtrip.txt");
        let _ = fs::remove_file(&path);

        let mut file = HistoryTrafficFile::new(&path);
        let (y, m, d) = local_today();
        let (y1, m1, d1) = date_days_ago(1);
        let (y2, m2, d2) = date_days_ago(2);
        file.today_traffic = HistoryTraffic {
            year: y,
            month: m,
            day: d,
            up_kbytes: 10,
            down_kbytes: 20,
            mixed: false,
        };
        file.history_traffics = vec![
            HistoryTraffic { year: y1, month: m1, day: d1, up_kbytes: 1, down_kbytes: 2, mixed: false },
            HistoryTraffic { year: y2, month: m2, day: d2, up_kbytes: 0, down_kbytes: 7, mixed: true },
        ];
        file.size = 3;
        file.save();

        let content = fs::read_to_string(&path).unwrap();
        assert!(content.starts_with("lines: \"3\""));
        assert!(content.contains(&format!("{:04}/{:02}/{:02} 10/20", y, m, d)));

        let mut loaded = HistoryTrafficFile::new(&path);
        loaded.load();
        assert_eq!(loaded.today_traffic.up_kbytes, 10);
        assert_eq!(loaded.today_traffic.down_kbytes, 20);
        assert_eq!(loaded.history_traffics.len(), 2);
        assert_eq!(loaded.size, 3);
        assert_eq!(loaded.today_up_traffic, 10 * 1024);
    }

    #[test]
    fn mixed_record_parsed_as_down_only() {
        let path = temp_path("mixed.txt");
        fs::write(&path, "lines: \"1\"\n2020/01/02 100\n").unwrap();
        let mut f = HistoryTrafficFile::new(&path);
        f.load();
        // 第一条数据行被当作今天的记录，但其日期不是今天 -> normalize 会把它移入历史
        // 未指定 DPI/日期，这里只检查读取逻辑本身
        let touched = f.traffics();
        assert!(touched.iter().any(|r| r.year == 2020 && r.month == 1 && r.day == 2 && r.mixed && r.down_kbytes == 100));
    }

    #[test]
    fn merge_sums_same_date_and_skips_duplicates_when_ignoring() {
        let path_a = temp_path("merge_a.txt");
        let path_b = temp_path("merge_b.txt");
        let _ = fs::remove_file(&path_a);
        let _ = fs::remove_file(&path_b);
        let (y, m, d) = local_today();
        let (y1, m1, d1) = date_days_ago(1);
        let (y2, m2, d2) = date_days_ago(2);

        let mut a = HistoryTrafficFile::new(&path_a);
        a.today_traffic = HistoryTraffic { year: y, month: m, day: d, up_kbytes: 5, down_kbytes: 5, mixed: false };
        a.history_traffics = vec![HistoryTraffic { year: y1, month: m1, day: d1, up_kbytes: 1, down_kbytes: 1, mixed: false }];

        let mut b = HistoryTrafficFile::new(&path_b);
        b.today_traffic = HistoryTraffic { year: y, month: m, day: d, up_kbytes: 3, down_kbytes: 3, mixed: false };
        b.history_traffics = vec![
            HistoryTraffic { year: y1, month: m1, day: d1, up_kbytes: 1, down_kbytes: 1, mixed: false },
            HistoryTraffic { year: y2, month: m2, day: d2, up_kbytes: 2, down_kbytes: 2, mixed: false },
        ];

        a.merge(&b, false);
        assert_eq!(a.today_traffic.up_kbytes, 8);
        assert_eq!(a.history_traffics.len(), 2);
        assert_eq!(a.history_traffics[0].up_kbytes, 2); // 同一天相加
        assert_eq!(a.history_traffics[1].day, d2);

        let mut c = HistoryTrafficFile::new(&path_b);
        c.today_traffic = HistoryTraffic { year: y, month: m, day: d, up_kbytes: 100, down_kbytes: 50, mixed: false };
        c.history_traffics.clear();
        a.merge(&c, true);
        assert_eq!(a.today_traffic.up_kbytes, 100); // 取较大值
        assert_eq!(a.today_traffic.down_kbytes, 50);
    }

    #[test]
    fn save_today_only_keeps_trailing_lines() {
        let path = temp_path("today_only.txt");
        let _ = fs::remove_file(&path);
        let (y, m, d) = local_today();
        let (y1, m1, d1) = date_days_ago(1);

        let mut f = HistoryTrafficFile::new(&path);
        f.today_traffic = HistoryTraffic { year: y, month: m, day: d, up_kbytes: 1, down_kbytes: 1, mixed: false };
        f.history_traffics = vec![HistoryTraffic { year: y1, month: m1, day: d1, up_kbytes: 9, down_kbytes: 9, mixed: false }];
        f.save();

        f.set_today_kbytes(42, 43);
        f.save_today_only();

        let mut g = HistoryTrafficFile::new(&path);
        g.load();
        assert_eq!(g.today_traffic.up_kbytes, 42);
        assert_eq!(g.today_traffic.down_kbytes, 43);
        assert_eq!(g.history_traffics.len(), 1);
        assert_eq!(g.history_traffics[0].up_kbytes, 9);
    }

    #[test]
    fn parse_int_bytes_matches_atoll() {
        assert_eq!(parse_int_bytes(b"2026"), 2026);
        assert_eq!(parse_int_bytes(b"  42"), 42);
        assert_eq!(parse_int_bytes(b"-7"), -7);
        assert_eq!(parse_int_bytes(b"123abc"), 123);
        assert_eq!(parse_int_bytes(&[0xFF, b'1', b'2']), 0);
    }

    #[test]
    fn load_survives_non_utf8_bytes() {
        let path = temp_path("non_utf8.txt");
        let mut bytes: Vec<u8> = Vec::new();
        bytes.extend_from_slice(b"lines: \"3\"\r\n");
        bytes.extend_from_slice(b"2001/01/02 10/20\r\n");
        // 非 UTF-8 + 恰好 12 字节以上的乱码行：既不能让整个文件失效，也不能 panic
        bytes.extend_from_slice(&[0xC4, 0xE3, 0xBA, 0xC3, b'/', b'1', b'2', b'/', b'3', b'4', b'5', b'6', b'\r', b'\n']);
        bytes.extend_from_slice(b"2001/01/01 5/6\r\n");
        fs::write(&path, &bytes).unwrap();

        let mut f = HistoryTrafficFile::new(&path);
        f.load();
        assert_eq!(f.history_traffics.len(), 2);
        let r0 = f
            .history_traffics
            .iter()
            .find(|r| r.year == 2001 && r.month == 1 && r.day == 2)
            .expect("2001/01/02 record should be kept");
        assert_eq!((r0.up_kbytes, r0.down_kbytes), (10, 20));
        let r1 = f
            .history_traffics
            .iter()
            .find(|r| r.year == 2001 && r.month == 1 && r.day == 1)
            .expect("2001/01/01 record should be kept");
        assert_eq!((r1.up_kbytes, r1.down_kbytes), (5, 6));
    }
}
