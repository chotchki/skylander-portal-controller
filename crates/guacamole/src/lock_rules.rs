//! A puzzle lock's board and its rules (openspec AS.1690, AS.1692; the
//! spec's `A puzzle lock's board plays by turns and gravity`), pure: no
//! Bevy, no I/O. What the original's `Mechanics_LockPuzzle.ai` and
//! `Gremlin_LockPuzzle.ai` do, in our own words:
//!
//! - **The board.** A grid `width` by `height`, read from a string the
//!   level holds (never kept here: [`Board::parse`] takes it at run time):
//!   rows top first, so the first row is `y = height - 1`; a newline ends a
//!   row. `#` is the edge wall, `w` a block and `b` a bracket (all three
//!   solid, either case for the letters), `l` an orb, a space nothing,
//!   `1` `2` `3` teleporters (the tiles sharing a digit a pair), `<` `>`
//!   `^` `v` pusher belts. A danger ball (AS.1691) or any other character
//!   refuses the board, so a lock whose board this module can't play is
//!   never played half.
//! - **A turn.** Left or right turns the board a quarter: the rotation state
//!   steps -1 or +1 (mod 4), the board starts at state 3. Down is +x, +y, -x
//!   and -y at states 0 to 3. Nothing on the board moves but the gremlin.
//! - **Gravity.** After each turn (and once at the start, as he falls in)
//!   the gremlin moves along down to the cell before the first piece that
//!   isn't an orb (off the grid counts as a wall), and every orb on a cell he
//!   stands on or passes is collected. Each turn counts one.
//! - **What he lands against.** A wall, block or bracket holds him. A
//!   teleporter sends him to its partner's own cell (the other tile of its
//!   digit; with more than two, the last other in string order), and he
//!   falls on from there along the same down. A belt tile carries him into
//!   its exit's cell (the belt tile whose id is one more than this one's,
//!   if exactly one has it, else this one), taking orbs within 0.6 of a
//!   cell of that slide, and he falls on from there. These chain; a settle
//!   that comes back to a cell it already rested in stops there (the
//!   original would go round for good; no board on the disc needs it).
//! - **Belt ids** are the original's ([`belt_ids`]): a belt's end is the
//!   tile its arrows point at, and its id comes out one past its tracks'
//!   when the parse meets the run end first or toward it; vertical runs,
//!   read top first, come out as the script's own lookups leave them.
//! - **The end.** Every orb collected wins, rated by the turns against the
//!   board's three counts: at most `perfect`, at most `excellent`, at most
//!   `good`, otherwise solved. There is no limit and no loss on a board
//!   without a danger ball.

use std::collections::{HashSet, VecDeque};

/// The rotation state a board starts at (the original's `initialize
/// board`): down is -y.
pub const START_ROTATION: u8 = 3;

/// Down at each rotation state, as a step on the grid.
const DOWN: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// How far from a belt's slide an orb is taken, in cells (the original's 3
/// units on its 5-unit cells).
pub const SLIDE_REACH: f32 = 0.6;

/// A belt tile: the way its arrows carry, whether it is its run's end, and
/// its id as the original numbers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Belt {
    pub way: (i32, i32),
    pub end: bool,
    pub id: i32,
}

/// One cell of a board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    Empty,
    Solid,
    Orb,
    /// A teleporter, by its digit.
    Teleporter(u8),
    Belt(Belt),
}

impl Cell {
    /// Whether the gremlin passes through it.
    pub fn open(self) -> bool {
        matches!(self, Cell::Empty | Cell::Orb)
    }
}

/// Why a board isn't played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Under 2 by 2, or a side past 64.
    Size(i32, i32),
    /// A row or a cell past the board's size.
    Overflows,
    /// A piece these rules don't play, by its character.
    Piece(char),
    /// The board places a danger ball (AS.1691).
    DangerBall,
    /// The start off the board or on a piece.
    Start(i32, i32),
    /// No orb to collect.
    NoOrbs,
    /// The puzzle data's size, start or string didn't read.
    Unread,
}

/// A belt character's way and its orientation's place in the original's
/// numbering order (0, 90, 180, 270).
fn belt_of(c: char) -> Option<((i32, i32), usize)> {
    match c {
        '<' => Some(((-1, 0), 0)),
        'v' | 'V' => Some(((0, -1), 1)),
        '>' => Some(((1, 0), 2)),
        '^' => Some(((0, 1), 3)),
        _ => None,
    }
}

/// The original's belt ids (`Lockmaster - Parse Puzzle String`'s second
/// half), for belt tiles given as `(x, y, orientation index, end)` in string
/// order: per orientation, each tile reads its neighbour one cell toward -x
/// (orientations 0 and 180) or -y (90 and 270) among that orientation's
/// tiles. At 0 and 90: a neighbour that is an end gives its id - 1, a track
/// its id. At 180 and 270: the tile itself an end gives the neighbour's id
/// + 1, else the neighbour's id. No neighbour: a counter's value (from 2,
/// then + 3). A neighbour not numbered yet reads 0, as the original's
/// unset field does.
pub fn belt_ids(tiles: &[(i32, i32, usize, bool)]) -> Vec<i32> {
    let mut ids = vec![0; tiles.len()];
    let mut counter = 2;
    for o in 0..4 {
        let group: Vec<usize> = (0..tiles.len()).filter(|&i| tiles[i].2 == o).collect();
        for &i in &group {
            let (x, y, _, end) = tiles[i];
            let at = if o % 2 == 0 { (x - 1, y) } else { (x, y - 1) };
            let n = group
                .iter()
                .copied()
                .find(|&j| (tiles[j].0, tiles[j].1) == at);
            ids[i] = match n {
                None => {
                    counter += 3;
                    counter - 3
                }
                Some(j) if o < 2 => {
                    if tiles[j].3 {
                        ids[j] - 1
                    } else {
                        ids[j]
                    }
                }
                Some(j) => {
                    if end {
                        ids[j] + 1
                    } else {
                        ids[j]
                    }
                }
            };
        }
    }
    ids
}

/// A board as its level defines it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    pub width: i32,
    pub height: i32,
    cells: Vec<Cell>,
    pub start: (i32, i32),
    /// The most turns for perfect, excellent and good.
    pub counts: [u32; 3],
}

impl Board {
    /// The board from the level's string and its puzzle data: `size` and
    /// `start` as cells, `danger` the danger ball's start (none at (-1, -1)).
    pub fn parse(
        text: &str,
        size: (i32, i32),
        start: (i32, i32),
        danger: Option<(i32, i32)>,
        counts: [u32; 3],
    ) -> Result<Self, Refused> {
        let (width, height) = size;
        if !(2..=64).contains(&width) || !(2..=64).contains(&height) {
            return Err(Refused::Size(width, height));
        }
        if danger.is_some_and(|d| d != (-1, -1)) {
            return Err(Refused::DangerBall);
        }
        let rows: Vec<&str> = text.split('\n').map(|r| r.trim_end_matches('\r')).collect();
        if rows.len() as i32 > height + 1
            || (rows.len() as i32 == height + 1 && !rows[height as usize].is_empty())
        {
            return Err(Refused::Overflows);
        }
        let mut chars = vec![' '; (width * height) as usize];
        for (i, row) in rows.iter().enumerate() {
            let y = height - 1 - i as i32;
            for (x, c) in row.chars().enumerate() {
                if x as i32 >= width || y < 0 {
                    return Err(Refused::Overflows);
                }
                chars[(y * width + x as i32) as usize] = c;
            }
        }
        let at = |x: i32, y: i32| -> char {
            if x >= 0 && y >= 0 && x < width && y < height {
                chars[(y * width + x) as usize]
            } else {
                '\0'
            }
        };
        let mut cells = vec![Cell::Empty; (width * height) as usize];
        // Belt tiles in string order: top row first, left to right.
        let mut belts: Vec<(i32, i32, usize, bool)> = Vec::new();
        for y in (0..height).rev() {
            for x in 0..width {
                let c = at(x, y);
                cells[(y * width + x) as usize] = match c {
                    ' ' => Cell::Empty,
                    '#' | 'w' | 'W' | 'b' | 'B' => Cell::Solid,
                    'l' | 'L' => Cell::Orb,
                    '1' | '2' | '3' => Cell::Teleporter(c as u8 - b'0'),
                    other => match belt_of(other) {
                        Some((way, o)) => {
                            // The run's end: the tile its arrows point at.
                            let next = at(x + way.0, y + way.1);
                            let same = belt_of(next).is_some_and(|(w, _)| w == way);
                            belts.push((x, y, o, !same));
                            Cell::Empty
                        }
                        None => return Err(Refused::Piece(other)),
                    },
                };
            }
        }
        let ids = belt_ids(&belts);
        for (&(x, y, o, end), id) in belts.iter().zip(ids) {
            let way = [(-1, 0), (0, -1), (1, 0), (0, 1)][o];
            cells[(y * width + x) as usize] = Cell::Belt(Belt { way, end, id });
        }
        let board = Self {
            width,
            height,
            cells,
            start,
            counts,
        };
        if !board.cell(start).is_some_and(Cell::open) {
            return Err(Refused::Start(start.0, start.1));
        }
        if board.orbs().is_empty() {
            return Err(Refused::NoOrbs);
        }
        Ok(board)
    }

    /// The cell at `at`, none off the grid.
    pub fn cell(&self, at: (i32, i32)) -> Option<Cell> {
        let (x, y) = at;
        (x >= 0 && y >= 0 && x < self.width && y < self.height)
            .then(|| self.cells[(y * self.width + x) as usize])
    }

    /// Whether the gremlin can't pass `at`: any piece but an orb, or off
    /// the grid.
    pub fn solid(&self, at: (i32, i32)) -> bool {
        !self.cell(at).is_some_and(Cell::open)
    }

    /// Every orb, bottom row first.
    pub fn orbs(&self) -> Vec<(i32, i32)> {
        self.all(|c| c == Cell::Orb)
    }

    fn all(&self, want: impl Fn(Cell) -> bool) -> Vec<(i32, i32)> {
        (0..self.height)
            .flat_map(|y| (0..self.width).map(move |x| (x, y)))
            .filter(|&p| self.cell(p).is_some_and(&want))
            .collect()
    }

    /// Where a teleporter at `from` sends him: the last other tile of its
    /// digit in string order (top row first); none for a lone one.
    pub fn partner(&self, from: (i32, i32)) -> Option<(i32, i32)> {
        let Some(Cell::Teleporter(d)) = self.cell(from) else {
            return None;
        };
        let mut same = self.all(|c| c == Cell::Teleporter(d));
        // String order: rows top first.
        same.sort_by_key(|&(x, y)| (-y, x));
        same.into_iter().rev().find(|&p| p != from)
    }

    /// Where a belt tile at `from` carries him: the belt tile whose id is
    /// one more, if exactly one has it, else `from` itself.
    pub fn belt_exit(&self, from: (i32, i32)) -> Option<(i32, i32)> {
        let Some(Cell::Belt(b)) = self.cell(from) else {
            return None;
        };
        let next = self.all(|c| matches!(c, Cell::Belt(o) if o.id == b.id + 1));
        Some(if next.len() == 1 { next[0] } else { from })
    }
}

/// A quarter turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    Left,
    Right,
}

/// How a win rates its turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rating {
    Perfect,
    Excellent,
    Good,
    Solved,
}

impl Rating {
    pub fn of(turns: u32, counts: [u32; 3]) -> Self {
        if turns <= counts[0] {
            Self::Perfect
        } else if turns <= counts[1] {
            Self::Excellent
        } else if turns <= counts[2] {
            Self::Good
        } else {
            Self::Solved
        }
    }
}

/// A board in play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Puzzle {
    pub board: Board,
    /// Where the gremlin stands.
    pub at: (i32, i32),
    /// 0 to 3; down is [`Puzzle::down`].
    pub rotation: u8,
    /// The orbs he has, in the order he took them.
    pub collected: Vec<(i32, i32)>,
    pub turns: u32,
}

impl Puzzle {
    /// The board at its start: he falls in under the start's rotation.
    pub fn new(board: Board) -> Self {
        let at = board.start;
        let mut p = Self {
            board,
            at,
            rotation: START_ROTATION,
            collected: Vec::new(),
            turns: 0,
        };
        p.fall();
        p
    }

    /// Back to the start, the turns at 0.
    pub fn reset(&mut self) {
        *self = Self::new(self.board.clone());
    }

    /// Down now, as a step on the grid.
    pub fn down(&self) -> (i32, i32) {
        DOWN[usize::from(self.rotation)]
    }

    /// A quarter turn and the gremlin's fall after it; nothing once won.
    /// The cells he rested in or passed through, his landing last.
    pub fn turn(&mut self, turn: Turn) -> Vec<(i32, i32)> {
        if self.won() {
            return Vec::new();
        }
        self.rotation = match turn {
            Turn::Right => (self.rotation + 1) % 4,
            Turn::Left => (self.rotation + 3) % 4,
        };
        self.turns += 1;
        self.fall()
    }

    /// He moves down until the next cell is a piece, taking each orb; a
    /// teleporter or a belt he lands against moves him on and he falls
    /// again from there, until a wall holds him or he comes back to a cell
    /// he rested in this settle.
    fn fall(&mut self) -> Vec<(i32, i32)> {
        let (dx, dy) = self.down();
        let mut path = Vec::new();
        let mut rested = HashSet::new();
        self.take(self.at);
        loop {
            while !self.board.solid((self.at.0 + dx, self.at.1 + dy)) {
                self.at = (self.at.0 + dx, self.at.1 + dy);
                self.take(self.at);
                path.push(self.at);
            }
            if !rested.insert(self.at) {
                break;
            }
            let against = (self.at.0 + dx, self.at.1 + dy);
            let to = match self.board.cell(against) {
                Some(Cell::Teleporter(_)) => self.board.partner(against),
                Some(Cell::Belt(_)) => {
                    let exit = self.board.belt_exit(against);
                    if let Some(e) = exit {
                        self.slide_take(self.at, e);
                    }
                    exit
                }
                _ => None,
            };
            let Some(to) = to else { break };
            self.at = to;
            path.push(to);
        }
        path
    }

    /// Every orb within [`SLIDE_REACH`] of the straight slide `from` `to`.
    fn slide_take(&mut self, from: (i32, i32), to: (i32, i32)) {
        let (ax, ay) = (from.0 as f32, from.1 as f32);
        let (vx, vy) = ((to.0 - from.0) as f32, (to.1 - from.1) as f32);
        let len2 = vx * vx + vy * vy;
        for o in self.board.orbs() {
            let (px, py) = (o.0 as f32 - ax, o.1 as f32 - ay);
            let t = if len2 > 0.0 {
                ((px * vx + py * vy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (cx, cy) = (px - t * vx, py - t * vy);
            if (cx * cx + cy * cy).sqrt() <= SLIDE_REACH {
                self.take(o);
            }
        }
    }

    fn take(&mut self, at: (i32, i32)) {
        if self.board.cell(at) == Some(Cell::Orb) && !self.collected.contains(&at) {
            self.collected.push(at);
        }
    }

    /// Every orb collected.
    pub fn won(&self) -> bool {
        self.collected.len() == self.board.orbs().len()
    }

    /// The rating, once won.
    pub fn rating(&self) -> Option<Rating> {
        self.won()
            .then(|| Rating::of(self.turns, self.board.counts))
    }

    /// The fewest turns that win from here, breadth first: none when no
    /// turns do.
    pub fn solve(&self) -> Option<Vec<Turn>> {
        type State = ((i32, i32), u8, Vec<(i32, i32)>);
        let key = |p: &Puzzle| -> State {
            let mut c = p.collected.clone();
            c.sort_unstable();
            (p.at, p.rotation, c)
        };
        let mut seen: HashSet<State> = HashSet::from([key(self)]);
        let mut queue = VecDeque::from([(self.clone(), Vec::new())]);
        while let Some((p, path)) = queue.pop_front() {
            if p.won() {
                return Some(path);
            }
            for t in [Turn::Left, Turn::Right] {
                let mut next = p.clone();
                next.turn(t);
                if seen.insert(key(&next)) {
                    let mut way = path.clone();
                    way.push(t);
                    queue.push_back((next, way));
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A board of our own, 6 by 5: an orb in the top right, a block under
    /// the start's right.
    const OURS: &str = "######\n#   l#\n# w  #\n#    #\n######";

    fn ours() -> Board {
        Board::parse(OURS, (6, 5), (1, 2), None, [3, 4, 5]).unwrap()
    }

    #[test]
    fn the_first_row_is_the_top() {
        let b = ours();
        assert_eq!(b.cell((4, 3)), Some(Cell::Orb));
        assert_eq!(b.cell((2, 2)), Some(Cell::Solid));
        assert_eq!(b.cell((0, 0)), Some(Cell::Solid));
        assert_eq!(b.cell((1, 1)), Some(Cell::Empty));
        assert_eq!(b.orbs(), vec![(4, 3)]);
    }

    #[test]
    fn the_letters_read_in_either_case() {
        let b = Board::parse("#WBL\n#wbl", (4, 2), (0, 0), None, [1, 2, 3]);
        assert_eq!(b.unwrap_err(), Refused::Start(0, 0));
        let b = Board::parse("  WL\n Bwl", (4, 2), (0, 0), None, [1, 2, 3]).unwrap();
        assert_eq!(b.cell((2, 1)), Some(Cell::Solid));
        assert_eq!(b.cell((1, 0)), Some(Cell::Solid));
        assert_eq!(b.orbs(), vec![(3, 0), (3, 1)]);
    }

    #[test]
    fn a_piece_it_doesnt_play_refuses_the_board() {
        for c in ['x', '4', '@', '*'] {
            let text = format!("##########\n#  {c}  l  #\n##########");
            assert_eq!(
                Board::parse(&text, (10, 3), (1, 1), None, [1, 2, 3]),
                Err(Refused::Piece(c))
            );
        }
    }

    #[test]
    fn a_danger_ball_refuses_the_board_and_none_doesnt() {
        assert_eq!(
            Board::parse(OURS, (6, 5), (1, 2), Some((3, 1)), [3, 4, 5]),
            Err(Refused::DangerBall)
        );
        assert!(Board::parse(OURS, (6, 5), (1, 2), Some((-1, -1)), [3, 4, 5]).is_ok());
    }

    #[test]
    fn a_board_past_its_size_or_without_orbs_or_a_start_is_refused() {
        assert_eq!(
            Board::parse(OURS, (5, 5), (1, 2), None, [1, 2, 3]),
            Err(Refused::Overflows)
        );
        assert_eq!(
            Board::parse(OURS, (6, 4), (1, 2), None, [1, 2, 3]),
            Err(Refused::Overflows)
        );
        assert_eq!(
            Board::parse("####\n#  #\n####", (4, 3), (1, 1), None, [1, 2, 3]),
            Err(Refused::NoOrbs)
        );
        assert_eq!(
            Board::parse(OURS, (6, 5), (2, 2), None, [1, 2, 3]),
            Err(Refused::Start(2, 2))
        );
        assert_eq!(
            Board::parse(OURS, (1, 5), (0, 0), None, [1, 2, 3]),
            Err(Refused::Size(1, 5))
        );
        // A trailing newline is no extra row.
        assert!(Board::parse(&format!("{OURS}\n"), (6, 5), (1, 2), None, [3, 4, 5]).is_ok());
    }

    #[test]
    fn a_teleporter_sends_him_to_its_partner_and_he_falls_on() {
        // He falls in against the lower 1, comes out at the upper 1 and
        // falls on down to the orb under it; the orb between isn't taken.
        let b = Board::parse(
            "######\n# l 1#\n#1  l#\n######",
            (6, 4),
            (1, 2),
            None,
            [1, 1, 1],
        )
        .unwrap();
        assert_eq!(b.partner((1, 1)), Some((4, 2)));
        assert_eq!(b.partner((4, 2)), Some((1, 1)));
        let p = Puzzle::new(b);
        assert_eq!(p.at, (4, 1));
        assert_eq!(p.collected, vec![(4, 1)], "not the orb he jumped past");
        assert!(!p.won());
    }

    #[test]
    fn a_blocked_exit_leaves_him_in_the_partners_cell() {
        let b = Board::parse(
            "######\n#  l #\n#1  1#\n######",
            (6, 4),
            (1, 2),
            None,
            [1, 1, 1],
        )
        .unwrap();
        let p = Puzzle::new(b);
        assert_eq!(p.at, (4, 1), "in the exit's own cell, the wall under it");
    }

    #[test]
    fn a_lone_teleporter_holds_him_as_a_wall() {
        let b = Board::parse("#####\n#  l#\n#1  #\n#####", (5, 4), (1, 2), None, [1, 1, 1])
            .unwrap();
        assert_eq!(b.partner((1, 1)), None);
        assert_eq!(Puzzle::new(b).at, (1, 2));
    }

    #[test]
    fn with_three_of_a_digit_the_last_other_in_string_order_is_the_exit() {
        let b = Board::parse(
            "#######\n#1   1#\n#  1 l#\n#######",
            (7, 4),
            (3, 1),
            None,
            [1, 1, 1],
        );
        // The start is on a teleporter: refused.
        assert_eq!(b.unwrap_err(), Refused::Start(3, 1));
        let b = Board::parse(
            "#######\n#1   1#\n#  1 l#\n#    l#\n#######",
            (7, 5),
            (1, 1),
            None,
            [1, 1, 1],
        )
        .unwrap();
        // String order: (1, 3), (5, 3), (3, 2).
        assert_eq!(b.partner((1, 3)), Some((3, 2)));
        assert_eq!(b.partner((3, 2)), Some((5, 3)));
        assert_eq!(b.partner((5, 3)), Some((3, 2)));
    }

    #[test]
    fn a_belt_carries_him_to_its_end_and_he_falls_on_from_there() {
        // A `>` run at y 1, x 1-3: he falls in against its first track and
        // is carried into its end's cell.
        let b = Board::parse(
            "#######\n#     #\n#>>> l#\n#######",
            (7, 4),
            (1, 2),
            None,
            [1, 1, 1],
        )
        .unwrap();
        assert_eq!(
            [(1, 1), (2, 1), (3, 1)].map(|c| match b.cell(c) {
                Some(Cell::Belt(x)) => (x.id, x.end, x.way),
                other => panic!("{other:?}"),
            }),
            [(2, false, (1, 0)), (2, false, (1, 0)), (3, true, (1, 0))]
        );
        assert_eq!(b.belt_exit((1, 1)), Some((3, 1)));
        assert_eq!(b.belt_exit((3, 1)), Some((3, 1)), "an end carries nowhere");
        let mut p = Puzzle::new(b);
        assert_eq!(p.at, (3, 1));
        // A turn right: down +x, out of the end onto the orb.
        p.turn(Turn::Right);
        assert_eq!(p.at, (5, 1));
        assert!(p.won());
    }

    #[test]
    fn a_left_belt_ends_at_its_left() {
        let b = Board::parse(
            "#######\n#   l #\n#<<<  #\n#######",
            (7, 4),
            (3, 2),
            None,
            [1, 1, 1],
        )
        .unwrap();
        let ids = [(1, 1), (2, 1), (3, 1)].map(|c| match b.cell(c) {
            Some(Cell::Belt(x)) => (x.id, x.end),
            other => panic!("{other:?}"),
        });
        assert_eq!(ids, [(2, true), (1, false), (1, false)]);
        assert_eq!(Puzzle::new(b).at, (1, 1));
    }

    #[test]
    fn a_slide_takes_the_orbs_beside_its_line() {
        // He lands against the `>` run's first track from above and slides
        // straight from (1, 2) into its end (4, 1): the orb at (2, 2) lies
        // 0.32 of a cell off that line and is taken; (3, 2), 0.63 off, and
        // (4, 3) aren't.
        let b = Board::parse(
            "########\n#   l  #\n# l l  #\n#>>>>  #\n########",
            (8, 5),
            (1, 2),
            None,
            [1, 1, 1],
        )
        .unwrap();
        let p = Puzzle::new(b);
        assert_eq!(p.at, (4, 1));
        assert_eq!(p.collected, vec![(2, 2)]);
    }

    #[test]
    fn vertical_belts_keep_the_originals_ids() {
        // A `v` run at x 2, y 3 to 1 (end at the bottom), given top first:
        // the tracks read their lower neighbour before it is numbered.
        assert_eq!(
            belt_ids(&[(2, 3, 1, false), (2, 2, 1, false), (2, 1, 1, true)]),
            vec![0, -1, 2]
        );
        // A `^` run at x 1, y 2 and 1 (end on top): the end reads 0 + 1.
        assert_eq!(belt_ids(&[(1, 2, 3, true), (1, 1, 3, false)]), vec![1, 2]);
        // Two runs: the counter goes on by 3.
        assert_eq!(
            belt_ids(&[(1, 1, 2, false), (2, 1, 2, true), (5, 4, 0, true)]),
            vec![5, 6, 2]
        );
    }

    #[test]
    fn a_belt_into_a_teleporter_chains() {
        let b = Board::parse(
            "#######\n#    l#\n#>>  1#\n#  1  #\n#######",
            (7, 5),
            (1, 3),
            None,
            [1, 1, 1],
        )
        .unwrap();
        // Down -y from (1, 3): against the `>` track at (1, 2), carried into
        // its end (2, 2), then on down to the wall at (2, 1).
        let mut p = Puzzle::new(b);
        assert_eq!(p.at, (2, 1));
        // Down +x from (2, 1): against the 1 at (3, 1), out at the other 1
        // (5, 2), the wall beyond it: he rests in its cell.
        p.turn(Turn::Right);
        assert_eq!(p.at, (5, 2));
    }

    #[test]
    fn a_settle_that_comes_back_to_a_cell_stops_there() {
        // Down +x into a `<` run's end from its far side: the end carries
        // him into itself, and from there its own track carries him back.
        let b = Board::parse("#######\n#   l #\n# <<< #\n#######", (7, 4), (1, 1), None, [1, 1, 1])
            .unwrap();
        let mut p = Puzzle::new(b);
        assert_eq!(p.at, (1, 1));
        p.turn(Turn::Right);
        assert_eq!(p.at, (2, 1), "in the end's cell, not round for good");
    }

    #[test]
    fn he_falls_in_down_minus_y_at_the_start() {
        let p = Puzzle::new(ours());
        assert_eq!(p.rotation, 3);
        assert_eq!(p.down(), (0, -1));
        assert_eq!(p.at, (1, 1));
        assert_eq!(p.turns, 0);
    }

    #[test]
    fn right_steps_the_rotation_up_and_left_down() {
        // Its orb walled off, so no turn wins and every one counts.
        let b = Board::parse("#######\n#   #l#\n#######", (7, 3), (1, 1), None, [1, 1, 1]).unwrap();
        let mut p = Puzzle::new(b);
        p.turn(Turn::Right);
        assert_eq!((p.rotation, p.down()), (0, (1, 0)));
        p.turn(Turn::Right);
        assert_eq!((p.rotation, p.down()), (1, (0, 1)));
        p.turn(Turn::Left);
        p.turn(Turn::Left);
        p.turn(Turn::Left);
        assert_eq!((p.rotation, p.down()), (2, (-1, 0)));
        assert_eq!(p.turns, 5);
    }

    #[test]
    fn he_stops_on_the_cell_before_the_first_solid_one() {
        let mut p = Puzzle::new(ours());
        // Down +x along y 1: x 2, 3, 4, then the wall at 5.
        assert_eq!(p.turn(Turn::Right), vec![(2, 1), (3, 1), (4, 1)]);
        assert_eq!(p.at, (4, 1));
        // Down +y along x 4: y 2, 3, then the wall; the orb at (4, 3) taken.
        p.turn(Turn::Right);
        assert_eq!(p.at, (4, 3));
        assert!(p.won());
        assert_eq!(p.rating(), Some(Rating::Perfect));
    }

    #[test]
    fn a_block_stops_him_short() {
        let mut p = Puzzle::new(ours());
        // Down -x from (1, 1) is the wall: he stays, the turn counted.
        p.turn(Turn::Left);
        assert_eq!((p.at, p.turns), ((1, 1), 1));
        // Down +y along x 1: (1, 2), (1, 3), then the wall.
        p.turn(Turn::Left);
        assert_eq!(p.at, (1, 3));
        // From (2, 3) down -y, the block at (2, 2) holds him.
        let mut r = Puzzle::new(ours());
        r.at = (2, 3);
        r.rotation = 0;
        r.turn(Turn::Left);
        assert_eq!((r.rotation, r.at), (3, (2, 3)));
    }

    #[test]
    fn an_orb_he_passes_is_taken_not_only_where_he_lands() {
        let b = Board::parse("#####\n# l #\n#####", (5, 3), (1, 1), None, [1, 1, 1]).unwrap();
        let mut p = Puzzle::new(b);
        assert!(!p.won());
        p.turn(Turn::Right);
        assert_eq!(p.at, (3, 1));
        assert!(p.won());
    }

    #[test]
    fn an_orb_under_the_start_is_taken_as_he_falls_in() {
        let b = Board::parse("###\n# #\n#l#\n###", (3, 4), (1, 2), None, [1, 1, 1]).unwrap();
        assert!(Puzzle::new(b).won());
    }

    #[test]
    fn every_orb_wins_not_the_first() {
        let b = Board::parse(
            "#####\n#l  #\n#  l#\n#####",
            (5, 4),
            (2, 2),
            None,
            [9, 9, 9],
        )
        .unwrap();
        let mut p = Puzzle::new(b);
        p.turn(Turn::Right);
        assert_eq!(p.collected.len(), 1);
        assert!(!p.won());
        assert_eq!(p.rating(), None);
    }

    #[test]
    fn a_won_board_takes_no_more_turns() {
        let mut p = Puzzle::new(ours());
        p.turn(Turn::Right);
        p.turn(Turn::Right);
        assert!(p.won());
        assert!(p.turn(Turn::Left).is_empty());
        assert_eq!((p.turns, p.rotation), (2, 1));
    }

    #[test]
    fn the_rating_counts_at_most_each() {
        let c = [8, 9, 10];
        assert_eq!(Rating::of(8, c), Rating::Perfect);
        assert_eq!(Rating::of(9, c), Rating::Excellent);
        assert_eq!(Rating::of(10, c), Rating::Good);
        assert_eq!(Rating::of(11, c), Rating::Solved);
    }

    #[test]
    fn reset_takes_him_back_with_no_turns() {
        let mut p = Puzzle::new(ours());
        p.turn(Turn::Right);
        p.reset();
        assert_eq!(p, Puzzle::new(ours()));
    }

    #[test]
    fn the_solver_finds_the_fewest_turns() {
        let p = Puzzle::new(ours());
        assert_eq!(p.solve(), Some(vec![Turn::Right, Turn::Right]));
        // Walled in: no turn reaches the orb.
        let b = Board::parse("#####\n# #l#\n#####", (5, 3), (1, 1), None, [1, 1, 1]).unwrap();
        assert_eq!(Puzzle::new(b).solve(), None);
    }
}
