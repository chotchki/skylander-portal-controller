//! A decoded picture: three 8-bit planes (luma, then the two chroma planes)
//! with their strides, and the picture's own size.
//!
//! A plane's width and height are what it shows; its buffer may run wider (the
//! stride) and taller (the rows) where a decoder keeps whole blocks past the
//! picture's edge. Which size a chroma plane has is the video pages' to say:
//! the decoder sets it and [`Frame::write_i420`] writes what each plane shows.

/// One plane. `data` holds `rows` rows of `stride` bytes; the first `width`
/// bytes of the first `height` rows are the picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plane {
    data: Vec<u8>,
    stride: usize,
    rows: usize,
    width: usize,
    height: usize,
}

impl Plane {
    /// A zeroed plane with no padding.
    pub fn new(width: usize, height: usize) -> Self {
        Self::padded(width, height, width, height)
    }

    /// A zeroed plane whose buffer is `stride` by `rows`.
    ///
    /// # Panics
    /// When the buffer is smaller than the picture. Decoders size planes from
    /// a header the container already bounded, so this is a decoder bug, not
    /// a hostile file.
    pub fn padded(width: usize, height: usize, stride: usize, rows: usize) -> Self {
        assert!(
            stride >= width && rows >= height,
            "a {width}x{height} plane in a {stride}x{rows} buffer"
        );
        Plane {
            data: vec![0; stride * rows],
            stride,
            rows,
            width,
            height,
        }
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// Bytes from one row's start to the next's.
    pub fn stride(&self) -> usize {
        self.stride
    }

    /// Rows in the buffer, at least [`height`](Self::height).
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// The whole buffer, padding included.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    /// The `width` bytes row `y` shows.
    pub fn row(&self, y: usize) -> &[u8] {
        &self.data[y * self.stride..y * self.stride + self.width]
    }

    pub fn row_mut(&mut self, y: usize) -> &mut [u8] {
        &mut self.data[y * self.stride..y * self.stride + self.width]
    }
}

/// A picture: luma (Y), then Cb (U), then Cr (V).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    planes: [Plane; 3],
}

impl Frame {
    pub fn new(y: Plane, u: Plane, v: Plane) -> Self {
        Frame { planes: [y, u, v] }
    }

    /// The picture's own width: what the luma plane shows.
    pub fn width(&self) -> usize {
        self.planes[0].width
    }

    pub fn height(&self) -> usize {
        self.planes[0].height
    }

    pub fn y(&self) -> &Plane {
        &self.planes[0]
    }

    pub fn u(&self) -> &Plane {
        &self.planes[1]
    }

    pub fn v(&self) -> &Plane {
        &self.planes[2]
    }

    /// Y, U, V.
    pub fn planes(&self) -> &[Plane; 3] {
        &self.planes
    }

    pub fn planes_mut(&mut self) -> &mut [Plane; 3] {
        &mut self.planes
    }

    /// Bytes [`write_i420`](Self::write_i420) writes.
    pub fn i420_len(&self) -> usize {
        self.planes.iter().map(|p| p.width * p.height).sum()
    }

    /// Replaces `out`'s contents with the picture as tightly packed planar
    /// 4:2:0: every row Y shows, then U's, then V's, no padding. That is the
    /// reference decoders' raw output, so a disc test compares it directly.
    pub fn write_i420(&self, out: &mut Vec<u8>) {
        out.clear();
        out.reserve(self.i420_len());
        for p in &self.planes {
            for y in 0..p.height {
                out.extend_from_slice(p.row(y));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered(width: usize, height: usize, stride: usize, rows: usize, base: u8) -> Plane {
        let mut p = Plane::padded(width, height, stride, rows);
        for (i, b) in p.data_mut().iter_mut().enumerate() {
            *b = base.wrapping_add(i as u8);
        }
        p
    }

    #[test]
    fn a_plane_shows_width_bytes_of_height_rows() {
        let p = numbered(3, 2, 5, 4, 0);
        assert_eq!(p.data().len(), 20);
        assert_eq!((p.width(), p.height(), p.stride(), p.rows()), (3, 2, 5, 4));
        assert_eq!(p.row(0), &[0, 1, 2]);
        assert_eq!(p.row(1), &[5, 6, 7]);
        let mut p = p;
        p.row_mut(1).copy_from_slice(&[9, 9, 9]);
        assert_eq!(&p.data()[5..9], &[9, 9, 9, 8]);
        let q = Plane::new(4, 3);
        assert_eq!((q.stride(), q.rows(), q.data().len()), (4, 3, 12));
    }

    #[test]
    #[should_panic(expected = "plane in a")]
    fn a_buffer_narrower_than_the_picture_is_a_bug() {
        Plane::padded(8, 8, 7, 8);
    }

    #[test]
    #[should_panic(expected = "plane in a")]
    fn a_buffer_shorter_than_the_picture_is_a_bug() {
        Plane::padded(8, 8, 8, 7);
    }

    #[test]
    fn i420_drops_the_padding_and_keeps_plane_order() {
        let f = Frame::new(
            numbered(4, 2, 8, 3, 0),
            numbered(2, 1, 4, 2, 100),
            numbered(2, 1, 4, 2, 200),
        );
        assert_eq!((f.width(), f.height()), (4, 2));
        assert_eq!(f.i420_len(), 8 + 2 + 2);
        let mut out = vec![0xee; 3];
        f.write_i420(&mut out);
        assert_eq!(
            out,
            vec![0, 1, 2, 3, 8, 9, 10, 11, 100, 101, 200, 201],
            "Y rows, then U, then V, no padding"
        );
        assert_eq!(f.y().row(1), &[8, 9, 10, 11]);
        assert_eq!(f.u().row(0), &[100, 101]);
        assert_eq!(f.v().row(0), &[200, 201]);
        assert_eq!(f.planes()[2], *f.v());
        let mut g = f.clone();
        g.planes_mut()[1].row_mut(0)[0] = 7;
        assert_eq!(g.u().row(0), &[7, 101]);
    }
}
