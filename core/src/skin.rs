//! 皮肤 XML 解析（`CSkinFile::LoadFromXml` 解析部分的 Rust 实现）。
//!
//! 仅负责把 XML 解析为结构化数据（文本颜色、字体、显示文本、布局、预览、插件映射），
//! DPI 缩放、插件项目匹配、GDI+/Direct2D 绘制仍由 MFC 界面壳完成。

use quick_xml::events::Event;
use quick_xml::Reader;

use crate::util::atoi_c;

#[derive(Debug, Clone, Default)]
pub struct SkinItem {
    pub node: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub align: i32,
    pub show: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SkinLayout {
    pub width: i32,
    pub height: i32,
    pub items: Vec<SkinItem>,
}

#[derive(Debug, Clone, Default)]
pub struct SkinData {
    pub text_color: Vec<u32>,
    pub specify_each_item_color: bool,
    pub skin_author: String,
    pub font_name: String,
    pub font_size: i32,
    pub font_style: i32,
    pub display_texts: Vec<(String, String)>,
    pub plugin_map: Vec<(String, String)>,
    pub text_height: i32,
    pub no_label: bool,
    pub layout_l: SkinLayout,
    pub layout_s: SkinLayout,
    pub preview_width: i32,
    pub preview_height: i32,
    pub preview_l: (i32, i32),
    pub preview_s: (i32, i32),
}

struct XmlNode {
    name: String,
    attrs: Vec<(String, String)>,
    text: String,
    children: Vec<XmlNode>,
}

impl XmlNode {
    fn attr(&self, name: &str) -> &str {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
            .unwrap_or("")
    }
}

fn parse_tree(xml: &str) -> Option<XmlNode> {
    let xml = xml.trim_start_matches('\u{feff}');
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut stack: Vec<XmlNode> = Vec::new();
    let mut root: Option<XmlNode> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let node = make_node(&e);
                stack.push(node);
            }
            Ok(Event::Empty(e)) => {
                let node = make_node(&e);
                attach(&mut stack, &mut root, node);
            }
            Ok(Event::End(_)) => {
                if let Some(node) = stack.pop() {
                    attach(&mut stack, &mut root, node);
                }
            }
            Ok(Event::Text(e)) => {
                if let Some(top) = stack.last_mut() {
                    if let Ok(text) = e.unescape() {
                        top.text.push_str(&text);
                    }
                }
            }
            Ok(Event::CData(e)) => {
                if let Some(top) = stack.last_mut() {
                    top.text
                        .push_str(&String::from_utf8_lossy(e.as_ref()));
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => return None,
            _ => {}
        }
    }
    // 未闭合的元素视为无效 XML
    if !stack.is_empty() {
        return None;
    }
    root
}

fn make_node(e: &quick_xml::events::BytesStart) -> XmlNode {
    let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
    let mut attrs = Vec::new();
    for attr in e.attributes().with_checks(false).flatten() {
        let key = String::from_utf8_lossy(attr.key.as_ref()).into_owned();
        let value = attr
            .unescape_value()
            .map(|v| v.into_owned())
            .unwrap_or_else(|_| String::from_utf8_lossy(attr.value.as_ref()).into_owned());
        attrs.push((key, value));
    }
    XmlNode {
        name,
        attrs,
        text: String::new(),
        children: Vec::new(),
    }
}

fn attach(stack: &mut Vec<XmlNode>, root: &mut Option<XmlNode>, node: XmlNode) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else if root.is_none() {
        *root = Some(node);
    }
}

fn string_to_bool(s: &str) -> bool {
    !s.is_empty() && s != "0"
}

fn layout_from_node(node: &XmlNode) -> SkinLayout {
    let mut layout = SkinLayout {
        width: atoi_c(node.attr("width")),
        height: atoi_c(node.attr("height")),
        items: Vec::new(),
    };
    for child in &node.children {
        layout.items.push(SkinItem {
            node: child.name.clone(),
            x: atoi_c(child.attr("x")),
            y: atoi_c(child.attr("y")),
            width: atoi_c(child.attr("width")),
            align: atoi_c(child.attr("align")),
            show: string_to_bool(child.attr("show")),
        });
    }
    layout
}

/// 解析 skin.xml 内容；解析失败返回 `None`。
pub fn parse_skin_xml(xml: &str) -> Option<SkinData> {
    let root = parse_tree(xml)?;
    let mut data = SkinData::default();
    // 与 C++ 一致：遍历文档根元素的子节点
    for child in &root.children {
        match child.name.as_str() {
            "skin" => {
                for item in &child.children {
                    match item.name.as_str() {
                        "text_color" => {
                            for piece in item.text.split(',') {
                                let piece = crate::util::normalize(piece);
                                if !piece.is_empty() {
                                    data.text_color.push(atoi_c(&piece) as u32);
                                }
                            }
                        }
                        "specify_each_item_color" => {
                            data.specify_each_item_color = string_to_bool(&item.text);
                        }
                        "skin_author" => {
                            data.skin_author = item.text.clone();
                        }
                        "font" => {
                            data.font_name = item.attr("name").to_string();
                            data.font_size = atoi_c(item.attr("size"));
                            data.font_style = atoi_c(item.attr("style"));
                        }
                        "display_text" => {
                            for dt in &item.children {
                                data.display_texts.push((dt.name.clone(), dt.text.clone()));
                            }
                        }
                        _ => {}
                    }
                }
            }
            "layout" => {
                data.text_height = atoi_c(child.attr("text_height"));
                data.no_label = string_to_bool(child.attr("no_label"));
                for sub in &child.children {
                    match sub.name.as_str() {
                        "layout_l" => data.layout_l = layout_from_node(sub),
                        "layout_s" => data.layout_s = layout_from_node(sub),
                        _ => {}
                    }
                }
            }
            "preview" => {
                data.preview_width = atoi_c(child.attr("width"));
                data.preview_height = atoi_c(child.attr("height"));
                for sub in &child.children {
                    match sub.name.as_str() {
                        "l" => {
                            data.preview_l = (atoi_c(sub.attr("x")), atoi_c(sub.attr("y")));
                        }
                        "s" => {
                            data.preview_s = (atoi_c(sub.attr("x")), atoi_c(sub.attr("y")));
                        }
                        _ => {}
                    }
                }
            }
            "plugin_map" => {
                for sub in &child.children {
                    data.plugin_map.push((sub.name.clone(), sub.text.clone()));
                }
            }
            _ => {}
        }
    }
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<root>
    <skin>
        <text_color>16768959,10022341,16777215</text_color>
        <specify_each_item_color>1</specify_each_item_color>
        <skin_author>zy</skin_author>
        <font name="Microsoft YaHei" size="9" style="3"/>
        <display_text>
            <up>上传: </up>
            <down>下载: </down>
        </display_text>
    </skin>
    <plugin_map>
        <time>ra1YX2g1</time>
    </plugin_map>
    <layout text_height="20" no_label="0">
        <layout_l width="232" height="107">
            <cpu x="14" y="3" width="106" align="0" show="1"/>
            <time x="142" y="57" width="94" align="2" show="0"/>
        </layout_l>
        <layout_s width="232" height="50">
            <up x="6" y="4" width="108" align="1" show="1"/>
        </layout_s>
    </layout>
    <preview width="250" height="170">
        <l x="1" y="2"/>
        <s x="3" y="112"/>
    </preview>
</root>"#;

    #[test]
    fn parses_skin_fields() {
        let data = parse_skin_xml(SAMPLE).unwrap();
        assert_eq!(data.text_color, vec![16768959, 10022341, 16777215]);
        assert!(data.specify_each_item_color);
        assert_eq!(data.skin_author, "zy");
        assert_eq!(data.font_name, "Microsoft YaHei");
        assert_eq!(data.font_size, 9);
        assert_eq!(data.font_style, 3);
        assert_eq!(data.display_texts.len(), 2);
        assert_eq!(data.display_texts[0], ("up".into(), "上传: ".into()));
        assert_eq!(
            data.plugin_map,
            vec![("time".to_string(), "ra1YX2g1".to_string())]
        );
        assert_eq!(data.text_height, 20);
        assert!(!data.no_label);
        assert_eq!(data.layout_l.width, 232);
        assert_eq!(data.layout_l.height, 107);
        assert_eq!(data.layout_l.items.len(), 2);
        assert_eq!(data.layout_l.items[1].align, 2);
        assert!(!data.layout_l.items[1].show);
        assert_eq!(data.layout_s.items[0].width, 108);
        assert_eq!(data.preview_width, 250);
        assert_eq!(data.preview_height, 170);
        assert_eq!(data.preview_l, (1, 2));
        assert_eq!(data.preview_s, (3, 112));
    }

    #[test]
    fn invalid_xml_returns_none() {
        assert!(parse_skin_xml("<root><skin>").is_none());
        assert!(parse_skin_xml("not xml").is_none());
    }
}
