use glam::DVec2;

/// Uniform grid over boxes, in one allocation per array.
pub(crate) struct Grid {
    origin: DVec2,
    cell: f64,
    width: usize,
    height: usize,
    /// Per cell, the range of `items`; one longer than the cells.
    starts: Vec<u32>,
    items: Vec<u32>,
}

/// Cell coordinates, inclusive.
#[derive(Clone, Copy)]
pub(crate) struct Cells {
    pub min: [usize; 2],
    pub max: [usize; 2],
}

impl Grid {
    /// `boxes` yields `(min, max)` corners; the item number is the position in
    /// the sequence.
    pub fn build(cell: f64, boxes: impl Iterator<Item = (DVec2, DVec2)> + Clone) -> Self {
        let (mut min, mut max) = (DVec2::MAX, DVec2::MIN);
        for (a, b) in boxes.clone() {
            min = min.min(a);
            max = max.max(b);
        }
        if min.x > max.x {
            (min, max) = (DVec2::ZERO, DVec2::ZERO);
        }
        let size = ((max - min) / cell).floor();
        let mut grid = Self {
            origin: min,
            cell,
            width: size.x as usize + 1,
            height: size.y as usize + 1,
            starts: vec![],
            items: vec![],
        };
        let mut starts = vec![0u32; grid.width * grid.height + 1];
        for (a, b) in boxes.clone() {
            grid.each_cell(grid.cells(a, b), |c| starts[c + 1] += 1);
        }
        for i in 1..starts.len() {
            starts[i] += starts[i - 1];
        }
        let mut next = starts.clone();
        let mut items = vec![0; starts[starts.len() - 1] as usize];
        for (i, (a, b)) in boxes.enumerate() {
            grid.each_cell(grid.cells(a, b), |c| {
                items[next[c] as usize] = i as u32;
                next[c] += 1;
            });
        }
        (grid.starts, grid.items) = (starts, items);
        grid
    }

    fn each_cell(&self, c: Cells, mut f: impl FnMut(usize)) {
        for y in c.min[1]..=c.max[1] {
            for x in c.min[0]..=c.max[0] {
                f(y * self.width + x);
            }
        }
    }

    /// Cells overlapping a box, clamped to the grid.
    pub fn cells(&self, min: DVec2, max: DVec2) -> Cells {
        let at = |p: DVec2| {
            let c = (p - self.origin) / self.cell;
            // Casting saturates negative values to zero.
            [
                (c.x as usize).min(self.width - 1),
                (c.y as usize).min(self.height - 1),
            ]
        };
        Cells {
            min: at(min),
            max: at(max),
        }
    }

    /// Visits the items of every cell, with the cell's coordinates.  An item
    /// in several cells is visited several times.
    pub fn visit(&self, cells: Cells, mut f: impl FnMut(u32, [usize; 2])) {
        for y in cells.min[1]..=cells.max[1] {
            for x in cells.min[0]..=cells.max[0] {
                let c = y * self.width + x;
                for &i in &self.items[self.starts[c] as usize..self.starts[c + 1] as usize] {
                    f(i, [x, y]);
                }
            }
        }
    }

    pub fn bytes(&self) -> usize {
        4 * (self.starts.len() + self.items.len())
    }
}
