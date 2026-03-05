use gpui::prelude::*;
use gpui::*;

pub fn h_flex() -> Div { div().flex_row() }
pub fn test_flex2() -> Div { div().flex_dir(FlexDirection::Row) }
