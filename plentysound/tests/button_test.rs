use std::{rc::Rc, sync::Mutex};

use plentysound::widgets::{
    self,
    buttons::{AddButton, AddButtonProps},
};
use ratatui::{
    backend::{Backend, TestBackend},
    Terminal,
};

#[test]
fn test_fresh_initialized_button() {
    let mut backend = Rc::new(TestBackend::new(50, 5));
    let button_props = AddButtonProps { focused: true };
    let widget = AddButton::new(button_props);
    backend.clear().unwrap();
    let mut b1 = Rc::clone(&mut backend);
    // let b2 = ge.unwrap();

    let mut terminal = Terminal::new(*b1).unwrap();
    terminal
        .draw(|frame| frame.render_widget(&widget, frame.area()))
        .unwrap();

    backend.assert_buffer_lines(["                                                  "; 5]);
}
