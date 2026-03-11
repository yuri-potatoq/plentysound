use std::{io::IoSlice, pin::Pin, sync::Mutex, task::{Context, Poll}};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};



#[macro_export]
macro_rules! setup_widget_test {
    ($widget_type:ident => $props:expr, ($w:expr, $h:expr), $lines_content:expr, $($rest:tt)+) => {
        let mut buffer = Buffer::empty(Rect::new(0, 0, $w, $h));
        let widget = &$widget_type::new($props);

        widget.render(buffer.area, &mut buffer);

        #[allow(unused_mut)]
        let mut expected = Buffer::with_lines($lines_content);

        setup_widget_test!(@styles expected, $($rest)+);

        assert_eq!(buffer, expected);
    };

    (@styles $expected:ident, $rect_expr:expr, $style_expr:expr, $($rest:tt)+) => {
        $expected.set_style($rect_expr, $style_expr);
        setup_widget_test!(@styles $expected, $($rest)+);
    };

    (@styles $expected:ident, $rect_expr:expr, $style_expr:expr $(,)?) => {
        $expected.set_style($rect_expr, $style_expr);
    };
}



/// A mock async stream that stores written bytes and serves them back on read.
/// This simulates a loopback: send_message writes into the buffer,
/// and recv_message reads from the same buffer.
pub struct MockAsyncStream {
    buffer: Mutex<Vec<u8>>,
    read_pos: Mutex<usize>,
}

impl MockAsyncStream {
    pub fn new() -> Self {
        Self {
            buffer: Mutex::new(Vec::new()),
            read_pos: Mutex::new(0),
        }
    }

    pub fn with_data(data: Vec<u8>) -> Self {
        Self {
            buffer: Mutex::new(data),
            read_pos: Mutex::new(0),
        }
    }

    fn written_bytes(&self) -> Vec<u8> {
        self.buffer.lock().unwrap().clone()
    }
}

impl AsyncRead for MockAsyncStream {
    fn poll_read(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let data = self.buffer.lock().unwrap();
        let mut pos = self.read_pos.lock().unwrap();

        let remaining = &data[*pos..];
        if remaining.is_empty() {
            return Poll::Ready(Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "no more data",
            )));
        }

        let to_read = remaining.len().min(buf.remaining());
        buf.put_slice(&remaining[..to_read]);
        *pos += to_read;

        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for MockAsyncStream {
    fn poll_write(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        self.buffer.lock().unwrap().extend_from_slice(buf);
        Poll::Ready(Ok(buf.len()))
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        bufs: &[IoSlice<'_>],
    ) -> Poll<std::io::Result<usize>> {
        let mut total = 0;
        let mut buffer = self.buffer.lock().unwrap();
        for buf in bufs {
            buffer.extend_from_slice(buf);
            total += buf.len();
        }
        Poll::Ready(Ok(total))
    }

    fn is_write_vectored(&self) -> bool {
        false
    }
}
