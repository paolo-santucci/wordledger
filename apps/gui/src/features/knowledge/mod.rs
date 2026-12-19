//! The knowledgebase (V82, V136): the topic tree, the article with its source and
//! preview, the comparison of a file edited outside, and the attachments. It
//! owns this folder and its catalog fragment, so nothing shared changes with it.

#[cfg(test)]
mod knowledge_tests;
pub mod model;
mod render;
mod view;
pub mod worker;

pub use model::Model;
