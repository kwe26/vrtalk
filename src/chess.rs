//! Chess rules, the game on her table, and finding which square was clicked.
//!
//! The user plays white. Squares are numbered `rank * 8 + file`, so a1 is 0 and h8 is 63.

use glam::{Vec2, Vec3};

/// The board on the table, in the room's metres.
pub const CENTRE: Vec3 = Vec3::new(0.0, 0.8, 0.42);
pub const SQUARE: f32 = 0.065;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

impl Kind {
    pub fn height(self) -> f32 {
        match self {
            Kind::Pawn => 0.058,
            Kind::Rook => 0.064,
            Kind::Knight => 0.075,
            Kind::Bishop => 0.084,
            Kind::Queen => 0.098,
            Kind::King => 0.112,
        }
    }

    fn name(self) -> &'static str {
        ["pawn", "knight", "bishop", "rook", "queen", "king"][self as usize]
    }

    fn letter(self) -> char {
        ['p', 'n', 'b', 'r', 'q', 'k'][self as usize]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Piece {
    pub kind: Kind,
    pub white: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Move {
    pub from: usize,
    pub to: usize,
    pub promotion: Option<Kind>,
}

fn name_of(square: usize) -> String {
    format!("{}{}", (b'a' + (square % 8) as u8) as char, square / 8 + 1)
}

impl Move {
    /// "e2e4", or "a7a8q" for a promotion.
    pub fn uci(self) -> String {
        let extra = self.promotion.map(|k| k.letter().to_string()).unwrap_or_default();
        format!("{}{}{extra}", name_of(self.from), name_of(self.to))
    }
}

#[derive(Clone)]
pub struct Position {
    pub squares: [Option<Piece>; 64],
    pub white_to_move: bool,
    /// White short, white long, black short, black long.
    castling: [bool; 4],
    en_passant: Option<usize>,
    /// Half moves since a capture or pawn move.
    quiet: u32,
}

const KNIGHT: [(i32, i32); 8] = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];
const STRAIGHT: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const DIAGONAL: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

fn offset(square: usize, (df, dr): (i32, i32)) -> Option<usize> {
    let (f, r) = ((square % 8) as i32 + df, (square / 8) as i32 + dr);
    ((0..8).contains(&f) && (0..8).contains(&r)).then(|| (r * 8 + f) as usize)
}

impl Position {
    pub fn start() -> Self {
        Position::from_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq -").expect("the start position")
    }

    pub fn from_fen(fen: &str) -> Option<Self> {
        let mut parts = fen.split_whitespace();
        let mut squares = [None; 64];
        for (row, text) in parts.next()?.split('/').enumerate() {
            let mut file = 0;
            for c in text.chars() {
                if let Some(gap) = c.to_digit(10) {
                    file += gap as usize;
                    continue;
                }
                let kind = [Kind::Pawn, Kind::Knight, Kind::Bishop, Kind::Rook, Kind::Queen, Kind::King]
                    .into_iter()
                    .find(|k| k.letter() == c.to_ascii_lowercase())?;
                *squares.get_mut((7usize.checked_sub(row)?) * 8 + file)? = Some(Piece { kind, white: c.is_ascii_uppercase() });
                file += 1;
            }
        }
        let white_to_move = parts.next()? == "w";
        let rights = parts.next()?;
        let castling = ['K', 'Q', 'k', 'q'].map(|c| rights.contains(c));
        let en_passant = parts.next().and_then(|s| {
            let b = s.as_bytes();
            (b.len() == 2).then(|| (b[1] - b'1') as usize * 8 + (b[0] - b'a') as usize)
        });
        Some(Position { squares, white_to_move, castling, en_passant, quiet: 0 })
    }

    fn attacked(&self, square: usize, by_white: bool) -> bool {
        let is = |at: Option<usize>, kinds: &[Kind]| {
            at.and_then(|s| self.squares[s]).is_some_and(|p| p.white == by_white && kinds.contains(&p.kind))
        };
        // A pawn attacks forwards, so look backwards from the square.
        let back = if by_white { -1 } else { 1 };
        if is(offset(square, (1, back)), &[Kind::Pawn]) || is(offset(square, (-1, back)), &[Kind::Pawn]) {
            return true;
        }
        if KNIGHT.iter().any(|&d| is(offset(square, d), &[Kind::Knight])) {
            return true;
        }
        if STRAIGHT.iter().chain(&DIAGONAL).any(|&d| is(offset(square, d), &[Kind::King])) {
            return true;
        }
        for (directions, slider) in [(STRAIGHT, Kind::Rook), (DIAGONAL, Kind::Bishop)] {
            for d in directions {
                let mut at = square;
                while let Some(next) = offset(at, d) {
                    if self.squares[next].is_some() {
                        if is(Some(next), &[slider, Kind::Queen]) {
                            return true;
                        }
                        break;
                    }
                    at = next;
                }
            }
        }
        false
    }

    pub fn king(&self, white: bool) -> Option<usize> {
        self.squares.iter().position(|p| *p == Some(Piece { kind: Kind::King, white }))
    }

    pub fn in_check(&self) -> bool {
        self.king(self.white_to_move).is_some_and(|k| self.attacked(k, !self.white_to_move))
    }

    fn pseudo_moves(&self) -> Vec<Move> {
        let mut moves = Vec::new();
        let white = self.white_to_move;
        for (from, piece) in self.squares.iter().enumerate() {
            let Some(piece) = piece.filter(|p| p.white == white) else { continue };
            let free = |to: usize| self.squares[to].is_none_or(|p| p.white != white);
            let mut add = |to: usize| moves.push(Move { from, to, promotion: None });
            match piece.kind {
                Kind::Pawn => {
                    let ahead = if white { 1 } else { -1 };
                    let (start, last) = if white { (1, 7) } else { (6, 0) };
                    let mut targets = Vec::new();
                    if let Some(one) = offset(from, (0, ahead)).filter(|&s| self.squares[s].is_none()) {
                        targets.push(one);
                        if from / 8 == start {
                            targets.extend(offset(from, (0, 2 * ahead)).filter(|&s| self.squares[s].is_none()));
                        }
                    }
                    for df in [-1, 1] {
                        targets.extend(offset(from, (df, ahead)).filter(|&s| {
                            self.squares[s].is_some_and(|p| p.white != white) || self.en_passant == Some(s)
                        }));
                    }
                    for to in targets {
                        if to / 8 == last {
                            for kind in [Kind::Queen, Kind::Rook, Kind::Bishop, Kind::Knight] {
                                moves.push(Move { from, to, promotion: Some(kind) });
                            }
                        } else {
                            moves.push(Move { from, to, promotion: None });
                        }
                    }
                }
                Kind::Knight => KNIGHT.iter().filter_map(|&d| offset(from, d)).filter(|&t| free(t)).for_each(add),
                Kind::Bishop | Kind::Rook | Kind::Queen => {
                    let straight = (piece.kind != Kind::Bishop).then_some(STRAIGHT);
                    let diagonal = (piece.kind != Kind::Rook).then_some(DIAGONAL);
                    for d in straight.into_iter().chain(diagonal).flatten() {
                        let mut at = from;
                        while let Some(to) = offset(at, d).filter(|&t| free(t)) {
                            add(to);
                            if self.squares[to].is_some() {
                                break;
                            }
                            at = to;
                        }
                    }
                }
                Kind::King => {
                    STRAIGHT.iter().chain(&DIAGONAL).filter_map(|&d| offset(from, d)).filter(|&t| free(t)).for_each(&mut add);
                    let home = if white { 4 } else { 60 };
                    if from != home || self.attacked(home, !white) {
                        continue;
                    }
                    let rook = Some(Piece { kind: Kind::Rook, white });
                    let empty = |s: &[usize]| s.iter().all(|&s| self.squares[s].is_none());
                    let safe = |s: &[usize]| s.iter().all(|&s| !self.attacked(s, !white));
                    let side = if white { 0 } else { 2 };
                    if self.castling[side] && self.squares[home + 3] == rook && empty(&[home + 1, home + 2]) && safe(&[home + 1, home + 2]) {
                        add(home + 2);
                    }
                    if self.castling[side + 1] && self.squares[home - 4] == rook && empty(&[home - 1, home - 2, home - 3]) && safe(&[home - 1, home - 2]) {
                        add(home - 2);
                    }
                }
            }
        }
        moves
    }

    pub fn legal_moves(&self) -> Vec<Move> {
        let white = self.white_to_move;
        self.pseudo_moves()
            .into_iter()
            .filter(|&m| {
                let next = self.after(m);
                next.king(white).is_none_or(|k| !next.attacked(k, !white))
            })
            .collect()
    }

    /// The position after a move that is at least pseudo-legal.
    pub fn after(&self, m: Move) -> Position {
        let mut p = self.clone();
        let Some(mut piece) = p.squares[m.from].take() else { return p };
        let capture = p.squares[m.to].is_some();
        p.quiet = if capture || piece.kind == Kind::Pawn { 0 } else { p.quiet + 1 };
        if piece.kind == Kind::Pawn && Some(m.to) == p.en_passant {
            p.squares[m.from / 8 * 8 + m.to % 8] = None;
        }
        p.en_passant = (piece.kind == Kind::Pawn && m.from.abs_diff(m.to) == 16).then_some((m.from + m.to) / 2);
        if piece.kind == Kind::King && m.from.abs_diff(m.to) == 2 {
            let (rook_from, rook_to) = if m.to > m.from { (m.from + 3, m.from + 1) } else { (m.from - 4, m.from - 1) };
            p.squares[rook_to] = p.squares[rook_from].take();
        }
        // Moving from or onto a home square ends that right to castle.
        for (i, squares) in [[4, 7], [4, 0], [60, 63], [60, 56]].iter().enumerate() {
            if squares.contains(&m.from) || squares.contains(&m.to) {
                p.castling[i] = false;
            }
        }
        piece.kind = m.promotion.unwrap_or(piece.kind);
        p.squares[m.to] = Some(piece);
        p.white_to_move = !p.white_to_move;
        p
    }

    /// Neither side has enough left to give mate.
    fn bare(&self) -> bool {
        let others: Vec<Kind> = self.squares.iter().flatten().map(|p| p.kind).filter(|&k| k != Kind::King).collect();
        others.is_empty() || (others.len() == 1 && matches!(others[0], Kind::Knight | Kind::Bishop))
    }

    fn diagram(&self) -> String {
        let mut out = String::new();
        for rank in (0..8).rev() {
            out.push_str(&format!("{} ", rank + 1));
            for file in 0..8 {
                let c = self.squares[rank * 8 + file].map_or('.', |p| {
                    if p.white { p.kind.letter().to_ascii_uppercase() } else { p.kind.letter() }
                });
                out.push(c);
                out.push(' ');
            }
            out.push('\n');
        }
        out.push_str("  a b c d e f g h\n");
        out
    }

    /// A legal move with what it does, to help the model choose.
    fn describe(&self, m: Move) -> String {
        let mut text = m.uci();
        let Some(piece) = self.squares[m.from] else { return text };
        let mut notes = vec![piece.kind.name().to_string()];
        if let Some(taken) = self.squares[m.to] {
            notes.push(format!("takes {}", taken.kind.name()));
        }
        let next = self.after(m);
        if next.in_check() {
            notes.push(if next.legal_moves().is_empty() { "CHECKMATE" } else { "gives check" }.to_string());
        }
        if next.attacked(m.to, next.white_to_move) {
            notes.push("can then be taken".to_string());
        }
        text.push_str(&format!(" ({})", notes.join(", ")));
        text
    }
}

/// What the chat model is given when it is her turn.
#[derive(Clone)]
pub struct Turn {
    /// Which game this is, so that a late answer cannot land in a new one.
    pub game: u32,
    pub description: String,
    /// The legal moves, in UCI.
    pub legal: Vec<String>,
    /// Other ways of writing each of them ("Nf6", "exd5", "O-O"), lower case.
    other_names: Vec<(String, String)>,
}

impl Turn {
    /// The legal move she named, however she wrote it.
    pub fn named_move(&self, reply: &str) -> Option<String> {
        let lower = reply.to_lowercase();
        // The line after "MOVE:", or else the whole reply.
        let marked = lower.find("move:").map(|i| lower[i + 5..].trim_start().lines().next().unwrap_or(""));
        let words: Vec<String> = marked
            .unwrap_or(&lower)
            .split(|c: char| c.is_whitespace() || ",;:()[]\"'*`".contains(c))
            .map(|w| w.chars().filter(|c| !"+#!?=-.".contains(*c)).collect::<String>())
            .filter(|w| !w.is_empty())
            .collect();
        let exact = |w: &str| self.legal.iter().find(|m| m.as_str() == w).cloned();
        // "e7e5", or "e7 e5" written apart.
        let spelled = words.iter().enumerate().find_map(|(i, w)| {
            exact(w).or_else(|| words.get(i + 1).and_then(|next| exact(&format!("{w}{next}"))))
        });
        if spelled.is_some() || (marked.is_none() && words.len() > 2) {
            // In running text only the full form counts: "e5" there may be talk about the game.
            return spelled;
        }
        // A number from the list of moves.
        if let [only] = words.as_slice() {
            if let Ok(n) = only.parse::<usize>() {
                return self.legal.get(n.checked_sub(1)?).cloned();
            }
        }
        words.iter().find_map(|w| {
            let mut moves = self.other_names.iter().filter(|(name, _)| name == w).map(|(_, uci)| uci);
            let first = moves.next()?;
            // Two pieces that could both be meant is no choice at all.
            moves.all(|m| m == first).then(|| first.clone())
        })
    }
}

/// The ways a move is commonly written besides UCI, with check marks and dashes left out.
fn other_names(position: &Position, m: Move) -> Vec<String> {
    let Some(piece) = position.squares[m.from] else { return Vec::new() };
    let (from, to) = (name_of(m.from), name_of(m.to));
    let takes = position.squares[m.to].is_some() || (piece.kind == Kind::Pawn && m.from % 8 != m.to % 8);
    if piece.kind == Kind::King && m.from.abs_diff(m.to) == 2 {
        let short = if m.to > m.from { "oo" } else { "ooo" };
        return vec![short.to_string(), short.replace('o', "0")];
    }
    if piece.kind == Kind::Pawn {
        let promoted = m.promotion.map(|k| k.letter().to_string()).unwrap_or_default();
        let plain = if takes { format!("{}x{to}{promoted}", &from[..1]) } else { format!("{to}{promoted}") };
        return vec![plain, format!("{from}x{to}{promoted}")];
    }
    let letter = piece.kind.letter();
    let mut names = vec![format!("{from}x{to}")];
    for which in ["", &from[..1], &from[1..], &from] {
        names.push(format!("{letter}{which}{to}"));
        names.push(format!("{letter}{which}x{to}"));
    }
    names
}

pub struct Game {
    pub id: u32,
    pub position: Position,
    /// Every move so far, in UCI.
    pub moves: Vec<String>,
    /// The square of the piece the user has picked up.
    pub selected: Option<usize>,
    /// Set once the game has ended.
    pub result: Option<&'static str>,
    seen: Vec<([Option<Piece>; 64], bool)>,
}

impl Game {
    pub fn new(id: u32) -> Self {
        let position = Position::start();
        let seen = vec![(position.squares, true)];
        Game { id, position, moves: Vec::new(), selected: None, result: None, seen }
    }

    /// Plays a move given in UCI, if it is legal.
    pub fn play(&mut self, uci: &str) -> bool {
        if self.result.is_some() {
            return false;
        }
        let Some(m) = self.position.legal_moves().into_iter().find(|m| m.uci() == uci) else { return false };
        self.position = self.position.after(m);
        self.moves.push(uci.to_string());
        self.selected = None;
        let key = (self.position.squares, self.position.white_to_move);
        self.seen.push(key);
        self.result = if self.position.legal_moves().is_empty() {
            Some(match (self.position.in_check(), self.position.white_to_move) {
                (false, _) => "Stalemate",
                (true, true) => "Checkmate, she wins",
                (true, false) => "Checkmate, you win",
            })
        } else if self.position.quiet >= 100 || self.position.bare() || self.seen.iter().filter(|s| **s == key).count() >= 3 {
            Some("Draw")
        } else {
            None
        };
        true
    }

    /// Where the piece on `from` may go.
    pub fn targets(&self, from: usize) -> Vec<usize> {
        self.position.legal_moves().iter().filter(|m| m.from == from).map(|m| m.to).collect()
    }

    /// The user's click: picks up one of their pieces, or moves the picked one. Returns the move made.
    pub fn click(&mut self, square: usize) -> Option<String> {
        if !self.position.white_to_move || self.result.is_some() {
            return None;
        }
        if let Some(from) = self.selected {
            // Promotions list the queen first, which is what the user gets.
            if let Some(m) = self.position.legal_moves().into_iter().find(|m| m.from == from && m.to == square) {
                let uci = m.uci();
                self.play(&uci);
                return Some(uci);
            }
        }
        self.selected = self.position.squares[square].filter(|p| p.white).map(|_| square);
        None
    }

    pub fn turn(&self) -> Turn {
        let legal = self.position.legal_moves();
        let played = if self.moves.is_empty() { "none".to_string() } else { self.moves.join(" ") };
        let description = format!(
            "Board (capital letters are the user's white pieces, small letters are yours):\n{}\n\
             Moves so far: {played}\n{}Your legal moves: {}",
            self.position.diagram(),
            if self.position.in_check() { "You are in check.\n" } else { "" },
            legal.iter().enumerate().map(|(i, &m)| format!("{}. {}", i + 1, self.position.describe(m))).collect::<Vec<_>>().join("; "),
        );
        let other_names = legal
            .iter()
            .flat_map(|&m| other_names(&self.position, m).into_iter().map(move |name| (name, m.uci())))
            .collect();
        Turn { game: self.id, description, other_names, legal: legal.into_iter().map(Move::uci).collect() }
    }
}

pub fn square_centre(square: usize) -> Vec3 {
    // White's side is nearest the camera.
    CENTRE + Vec3::new(((square % 8) as f32 - 3.5) * SQUARE, 0.0, (3.5 - (square / 8) as f32) * SQUARE)
}

/// The camera over the table: what it looks at and where it stands, in the room's metres.
pub fn camera() -> (Vec3, Vec3) {
    let target = Vec3::new(0.0, 1.0, 0.27);
    (target, target + Vec3::new(0.0, 1.1, 1.0).normalize() * 2.5)
}

impl Game {
    /// The square the user means by pointing at `pointer`. `screen` places a point of the room on
    /// screen, and `square_size` is how wide a square looks there.
    ///
    /// Pieces overlap on screen, so only what the user can act on competes: their movable pieces
    /// and, with one picked up, the squares it can go to. The nearest of those wins.
    pub fn pick(&self, pointer: Vec2, screen: impl Fn(Vec3) -> Vec2, square_size: f32) -> Option<usize> {
        if !self.position.white_to_move || self.result.is_some() {
            return None;
        }
        let targets = self.selected.map_or_else(Vec::new, |from| self.targets(from));
        let movable: Vec<usize> = self.position.legal_moves().iter().map(|m| m.from).collect();
        (0..64)
            .filter(|s| targets.contains(s) || movable.contains(s))
            .map(|square| {
                let base = screen(square_centre(square));
                let height = self.position.squares[square].map_or(0.0, |p| p.kind.height());
                let top = screen(square_centre(square) + Vec3::Y * height);
                // Distance to the piece's outline, leaning towards its middle where two cross.
                let along = top - base;
                let t = ((pointer - base).dot(along) / along.length_squared().max(1e-6)).clamp(0.0, 1.0);
                let middle = base + along * 0.35;
                (square, pointer.distance(base + along * t) + 0.5 * pointer.distance(middle))
            })
            .filter(|&(_, d)| d < square_size * 0.9)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(square, _)| square)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(p: &Position, depth: u32) -> u64 {
        if depth == 0 {
            return 1;
        }
        p.legal_moves().into_iter().map(|m| count(&p.after(m), depth - 1)).sum()
    }

    /// Published move counts, which exercise castling, en passant, promotion and pins.
    #[test]
    fn move_counts_match_the_standard_ones() {
        assert_eq!(count(&Position::start(), 4), 197_281);
        let busy = Position::from_fen("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq -").unwrap();
        assert_eq!(count(&busy, 3), 97_862);
        let endgame = Position::from_fen("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - -").unwrap();
        assert_eq!(count(&endgame, 4), 43_238);
        let promoting = Position::from_fen("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq -").unwrap();
        assert_eq!(count(&promoting, 3), 9_467);
    }

    #[test]
    fn a_short_game_ends_in_mate_and_bad_moves_are_refused() {
        let mut game = Game::new(1);
        assert!(!game.play("e2e5"));
        for m in ["f2f3", "e7e5", "g2g4"] {
            assert!(game.play(m), "{m}");
        }
        let turn = game.turn();
        assert!(turn.description.contains("d8h4 (queen, CHECKMATE)"));
        for reply in ["MOVE: d8h4\nSAY: [proud] Got you!", "MOVE: Qh4#", "**Move:** d8-h4", "move: d8 h4", "I'll play d8h4 and win."] {
            assert_eq!(turn.named_move(reply).as_deref(), Some("d8h4"), "{reply}");
        }
        assert_eq!(turn.named_move("MOVE: Nc6").as_deref(), Some("b8c6"));
        assert_eq!(turn.named_move("1").as_deref(), Some(turn.legal[0].as_str()));
        for reply in ["", "Knight takes!", "MOVE: e2e4", "Watch my pawn on e5 now"] {
            assert_eq!(turn.named_move(reply), None, "{reply}");
        }
        assert!(game.play("d8h4"));
        assert_eq!(game.result, Some("Checkmate, she wins"));
    }

    /// Points at things through the same camera and window shape the app uses.
    #[test]
    fn pointing_at_a_piece_or_a_target_picks_it() {
        use glam::camera::rh::proj::opengl::perspective;
        use glam::camera::rh::view::look_at_mat4;
        let (width, height) = (400.0, 530.0);
        let (target, eye) = camera();
        let view = perspective(30f32.to_radians(), width / height, 0.05, 50.0) * look_at_mat4(eye, target, Vec3::Y);
        let screen = |p: Vec3| {
            let n = view.project_point3(p);
            Vec2::new((n.x + 1.0) * width / 2.0, (1.0 - n.y) * height / 2.0)
        };
        let size = screen(square_centre(27)).distance(screen(square_centre(28)));
        assert!(size > 25.0, "squares are big enough to click: {size}");

        let mut game = Game::new(1);
        for m in ["e2e4", "d7d5", "g1f3", "b8c6"] {
            assert!(game.play(m));
        }
        let movable: Vec<usize> = game.position.legal_moves().iter().map(|m| m.from).collect();
        for &from in &movable {
            let tall = game.position.squares[from].unwrap().kind.height();
            // Anywhere from the foot to the upper body of the piece.
            for up in [0.0, 0.35, 0.65] {
                let at = screen(square_centre(from) + Vec3::Y * tall * up);
                game.selected = None;
                assert_eq!(game.pick(at, screen, size), Some(from), "{} at {up}", name_of(from));
            }
            game.selected = Some(from);
            for to in game.targets(from) {
                let tall = game.position.squares[to].map_or(0.0, |p| p.kind.height());
                let at = screen(square_centre(to) + Vec3::Y * tall * 0.35);
                assert_eq!(game.pick(at, screen, size), Some(to), "{} to {}", name_of(from), name_of(to));
            }
        }
        game.selected = None;
        assert_eq!(game.click(52), None, "her pieces cannot be picked up");
        assert_eq!(game.click(28), None);
        assert_eq!(game.click(35).as_deref(), Some("e4d5"));
        assert_eq!(game.click(11), None, "not the user's turn");
    }
}
