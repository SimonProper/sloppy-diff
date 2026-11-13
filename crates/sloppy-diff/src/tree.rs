//! owner: D3a-WP2 — 30 §6.5 (tree.ts): compacted file tree, ICU collation via sloppy_core::js::locale_cmp

use sloppy_core::js::locale_cmp;
use sloppy_core::types::DiffFile;

use crate::path::display_path;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TreeNode {
    Dir {
        name: String,
        path: String,
        children: Vec<TreeNode>,
        additions: u32,
        deletions: u32,
    },
    /// `file`: index into the files slice
    File { name: String, file: usize },
}

impl TreeNode {
    fn name(&self) -> &str {
        match self {
            TreeNode::Dir { name, .. } | TreeNode::File { name, .. } => name,
        }
    }
}

/// D3a-R52: folders first, then files, each in `localeCompare(numeric)` order; single-folder chains merge.
pub fn file_tree(files: &[DiffFile]) -> Vec<TreeNode> {
    let mut root = TreeNode::Dir {
        name: String::new(),
        path: String::new(),
        children: vec![],
        additions: 0,
        deletions: 0,
    };
    for (index, file) in files.iter().enumerate() {
        let mut segments: Vec<&str> = display_path(file).split('/').collect();
        let name = segments.pop().unwrap_or_default().to_string();
        let mut dir = &mut root;
        for segment in segments {
            let TreeNode::Dir {
                path: parent, children, ..
            } = dir
            else {
                unreachable!()
            };
            let at = match children
                .iter()
                .position(|c| matches!(c, TreeNode::Dir { name, .. } if name == segment))
            {
                Some(at) => at,
                None => {
                    let path = if parent.is_empty() {
                        segment.to_string()
                    } else {
                        format!("{parent}/{segment}")
                    };
                    children.push(TreeNode::Dir {
                        name: segment.to_string(),
                        path,
                        children: vec![],
                        additions: 0,
                        deletions: 0,
                    });
                    children.len() - 1
                }
            };
            dir = &mut children[at];
        }
        let TreeNode::Dir { children, .. } = dir else {
            unreachable!()
        };
        children.push(TreeNode::File { name, file: index });
    }
    match finish(root, files) {
        TreeNode::Dir { children, .. } => children,
        TreeNode::File { .. } => unreachable!(),
    }
}

/// Indices of `files` in tree order (`DiffFile.id` = `file-N` follows it).
pub fn tree_order(files: &[DiffFile]) -> Vec<usize> {
    fn walk(nodes: &[TreeNode], out: &mut Vec<usize>) {
        for node in nodes {
            match node {
                TreeNode::Dir { children, .. } => walk(children, out),
                TreeNode::File { file, .. } => out.push(*file),
            }
        }
    }
    let mut out = Vec::with_capacity(files.len());
    walk(&file_tree(files), &mut out);
    out
}

/// Depth first: finish child dirs, add up counts, sort, then merge a lone child dir into this one.
fn finish(node: TreeNode, files: &[DiffFile]) -> TreeNode {
    let TreeNode::Dir {
        name,
        path,
        children,
        mut additions,
        mut deletions,
    } = node
    else {
        return node;
    };
    let mut children: Vec<TreeNode> = children.into_iter().map(|c| finish(c, files)).collect();
    for child in &children {
        let (a, d) = match child {
            TreeNode::Dir {
                additions, deletions, ..
            } => (*additions, *deletions),
            TreeNode::File { file, .. } => (files[*file].additions, files[*file].deletions),
        };
        additions += a;
        deletions += d;
    }
    let is_dir = |n: &TreeNode| matches!(n, TreeNode::Dir { .. });
    children.sort_by(|a, b| {
        is_dir(b)
            .cmp(&is_dir(a))
            .then_with(|| locale_cmp(a.name(), b.name(), true))
    });
    if !path.is_empty() && children.len() == 1 && is_dir(&children[0]) {
        let Some(TreeNode::Dir {
            name: only,
            path,
            children,
            additions,
            deletions,
        }) = children.pop()
        else {
            unreachable!()
        };
        return TreeNode::Dir {
            name: format!("{name}/{only}"),
            path,
            children,
            additions,
            deletions,
        };
    }
    TreeNode::Dir {
        name,
        path,
        children,
        additions,
        deletions,
    }
}
