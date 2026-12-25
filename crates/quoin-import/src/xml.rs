// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small helpers for reading Word's XML. Names are compared without their
//! namespaces, because Word's two dialects use different ones.

use roxmltree::Node;

pub fn elements<'a, 'i>(node: Node<'a, 'i>) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(Node::is_element)
}

pub fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    elements(node).find(|n| n.tag_name().name() == name)
}

pub fn attr<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name() == name)
        .map(|a| a.value())
}

/// All the text in `node`, however deep.
pub fn words(node: Node) -> String {
    let all = node.descendants().filter(Node::is_text);
    all.filter_map(|n| n.text()).collect()
}

/// Whether an on/off setting that is there is on: `<w:b/>` is, and
/// `<w:b w:val="0"/>` is not.
pub fn is_on(node: Node) -> bool {
    !matches!(attr(node, "val"), Some("0" | "false" | "off" | "none"))
}
