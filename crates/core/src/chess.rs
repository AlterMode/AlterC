// SPDX-License-Identifier: AGPL-3.0-or-later
//! Declarative app profiles and the built-in Chess board geometry/move parser.
//!
//! The bundled Chess profile intentionally ships with `regions.board = null`
//! and `calibration_required = true`: board pixel geometry has not been
//! verified on every macOS/Chess version, so nothing guesses clicks. A user
//! calibrates the board once (stored as JSON under
//! `Application Support/AlterC/profiles/chess.json`); until then the Chess
//! controller asks for calibration or hands off to the planner.

use serde::{Deserialize, Serialize};

use crate::pattern::regex_lite_matches_lenient;
use crate::watch::WatchRect;

pub const PROFILE_SCHEMA: u32 = 1;
pub const BUILTIN_CHESS_PROFILE_JSON: &str = include_str!("../profiles/chess.json");

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowTitlePatterns {
    pub user_turn: String,
    pub opponent_turn: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileRegions {
    pub board: Option<WatchRect>,
    pub status: Option<WatchRect>,
}

impl Default for ProfileRegions {
    fn default() -> Self {
        Self {
            board: None,
            status: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BoardSpec {
    pub cols: u32,
    pub rows: u32,
    pub drag: bool,
}

impl Default for BoardSpec {
    fn default() -> Self {
        Self {
            cols: 8,
            rows: 8,
            drag: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppProfile {
    pub schema: u32,
    pub bundle_id: String,
    pub name: String,
    /// True until the user confirms the board region on the real window.
    pub calibration_required: bool,
    pub window_title: WindowTitlePatterns,
    pub regions: ProfileRegions,
    pub board: BoardSpec,
    pub capabilities: Vec<String>,
}

impl Default for AppProfile {
    fn default() -> Self {
        Self {
            schema: PROFILE_SCHEMA,
            bundle_id: String::new(),
            name: String::new(),
            calibration_required: true,
            window_title: WindowTitlePatterns {
                user_turn: String::new(),
                opponent_turn: String::new(),
            },
            regions: ProfileRegions::default(),
            board: BoardSpec::default(),
            capabilities: Vec::new(),
        }
    }
}

impl AppProfile {
    pub fn builtin_chess() -> Self {
        let mut profile: AppProfile = serde_json::from_str(BUILTIN_CHESS_PROFILE_JSON)
            .expect("embedded Chess profile is valid JSON");
        // Defense in depth: the bundled profile must not claim calibration.
        if profile.regions.board.is_none() {
            profile.calibration_required = true;
        }
        profile
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema != PROFILE_SCHEMA {
            return Err(format!(
                "unsupported profile schema {} (expected {PROFILE_SCHEMA})",
                self.schema
            ));
        }
        if self.bundle_id.trim().is_empty() || self.name.trim().is_empty() {
            return Err("profile needs bundle_id and name".to_owned());
        }
        if self.window_title.user_turn.trim().is_empty()
            || self.window_title.opponent_turn.trim().is_empty()
        {
            return Err("profile needs user_turn and opponent_turn title patterns".to_owned());
        }
        crate::pattern::regex_lite_matches(&self.window_title.user_turn, "")
            .map_err(|err| format!("invalid user_turn pattern: {err}"))?;
        crate::pattern::regex_lite_matches(&self.window_title.opponent_turn, "")
            .map_err(|err| format!("invalid opponent_turn pattern: {err}"))?;
        if self.board.cols == 0
            || self.board.rows == 0
            || self.board.cols > 16
            || self.board.rows > 16
        {
            return Err("profile board cols/rows must be 1..=16".to_owned());
        }
        for region in [self.regions.board, self.regions.status]
            .into_iter()
            .flatten()
        {
            if !region.is_valid() {
                return Err("profile region must be a valid normalized rect".to_owned());
            }
        }
        if self.capabilities.len() > 16 {
            return Err("too many profile capabilities".to_owned());
        }
        Ok(())
    }

    pub fn calibrated(&self) -> bool {
        !self.calibration_required && self.regions.board.is_some_and(|r| r.is_valid())
    }

    /// Return a calibrated copy with the persisted board region.
    pub fn with_board_region(mut self, region: WatchRect) -> Result<Self, String> {
        if !region.is_valid() {
            return Err("board region must be a valid normalized rect".to_owned());
        }
        self.regions.board = Some(region);
        self.calibration_required = false;
        self.validate()?;
        Ok(self)
    }

    pub fn user_turn(&self, window_title: &str) -> bool {
        regex_lite_matches_lenient(&self.window_title.user_turn, window_title)
    }

    pub fn opponent_turn(&self, window_title: &str) -> bool {
        regex_lite_matches_lenient(&self.window_title.opponent_turn, window_title)
    }
}

pub fn profiles_dir(data_dir: &std::path::Path) -> std::path::PathBuf {
    data_dir.join("profiles")
}

/// Load the user override if present (and valid), otherwise the builtin.
/// Corrupt overrides produce an error string for Settings instead of silently
/// applying guessed geometry.
pub fn load_chess_profile(data_dir: &std::path::Path) -> (AppProfile, Option<String>) {
    let path = profile_path(data_dir, "com.apple.Chess");
    match std::fs::read_to_string(&path) {
        Ok(raw) => match serde_json::from_str::<AppProfile>(&raw) {
            Ok(profile) => match profile.validate() {
                Ok(()) => (profile, None),
                Err(err) => (
                    AppProfile::builtin_chess(),
                    Some(format!("chess.json: {err}")),
                ),
            },
            Err(err) => (
                AppProfile::builtin_chess(),
                Some(format!("chess.json is invalid: {err}")),
            ),
        },
        Err(_) => (AppProfile::builtin_chess(), None),
    }
}

/// Persist a calibrated profile under the data directory.
fn profile_path(dir: &std::path::Path, bundle_id: &str) -> std::path::PathBuf {
    let safe: String = bundle_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    profiles_dir(dir).join(format!("{safe}.json"))
}

pub fn save_profile(
    data_dir: &std::path::Path,
    profile: &AppProfile,
) -> Result<std::path::PathBuf, String> {
    profile.validate()?;
    let dir = profiles_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|err| format!("create {}: {err}", dir.display()))?;
    let path = profile_path(data_dir, &profile.bundle_id);
    let tmp = dir.join(format!(
        ".{}.json.tmp",
        profile
            .bundle_id
            .chars()
            .map(|ch| if ch == '.' || ch == '/' || ch == ':' {
                '_'
            } else {
                ch
            })
            .collect::<String>()
    ));
    let json = serde_json::to_string_pretty(profile).map_err(|err| err.to_string())?;
    std::fs::write(&tmp, json).map_err(|err| format!("write {}: {err}", tmp.display()))?;
    std::fs::rename(&tmp, &path).map_err(|err| format!("replace {}: {err}", path.display()))?;
    Ok(path)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Square {
    pub file: u8,
    pub rank: u8,
}

impl Square {
    pub fn parse(text: &str) -> Option<Self> {
        let mut chars = text.trim().chars();
        let file = chars.next()?.to_ascii_lowercase();
        let rank = chars.next()?;
        if chars.next().is_some() || !('a'..='h').contains(&file) || !('1'..='8').contains(&rank) {
            return None;
        }
        Some(Self {
            file: file as u8 - b'a',
            rank: rank as u8 - b'1',
        })
    }

    pub fn label(self) -> String {
        format!("{}{}", (b'a' + self.file) as char, self.rank + 1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChessMove {
    pub from: Square,
    pub to: Square,
}

impl ChessMove {
    pub fn compact(self) -> String {
        format!("{}{}", self.from.label(), self.to.label())
    }
}

/// Parse a simple spoken move into `(from, to)` squares. Supported examples:
/// `e2 e4`, `e2 to e4`, `e2 به e4`, `pawn e2 e4`, `پیاده e2 به e4`,
/// `from e2 to e4`. Anything with extra/ambiguous words is rejected with a
/// clear error asking the user to repeat the two squares; castling, piece
/// names beyond "pawn", and complete FEN/board recognition are out of scope.
pub fn parse_spoken_move(utterance: &str) -> Result<ChessMove, String> {
    let compact = normalize_digits(utterance.trim())
        .to_lowercase()
        .replace([' ', '\t', '\n', '-'], "");
    if compact.len() == 4
        && let (Some(from), Some(to)) =
            (Square::parse(&compact[0..2]), Square::parse(&compact[2..4]))
    {
        if from == to {
            return Err("Move source and destination are the same square.".to_owned());
        }
        return Ok(ChessMove { from, to });
    }
    let normalized = normalize_digits(utterance)
        .to_lowercase()
        .replace(['،', ',', '.', '!', '؟', '?', ':', ';'], " ");
    let connector_words = [
        "to",
        "from",
        "move",
        "pawn",
        "به",
        "تا",
        "از",
        "حرکت",
        "پیاده",
        "مهره",
        "ب",
        "harakat",
        "бе",
        "移动到",
    ];
    let mut squares: Vec<Square> = Vec::new();
    let mut unknown: Vec<String> = Vec::new();
    for token in normalized.split_whitespace() {
        if let Some(square) = Square::parse(token) {
            squares.push(square);
            continue;
        }
        if connector_words.contains(&token) {
            continue;
        }
        unknown.push(token.to_owned());
    }
    if !unknown.is_empty() {
        return Err(format!(
            "Move `{}` has unsupported words ({}). Say two squares like `e2 to e4` or `e2 به e4`.",
            utterance.trim(),
            unknown.join(", ")
        ));
    }
    if squares.len() != 2 {
        return Err(format!(
            "Move `{}` needs exactly two squares (got {}). Say something like `e2 به e4`.",
            utterance.trim(),
            squares.len()
        ));
    }
    if squares[0] == squares[1] {
        return Err("Move source and destination are the same square.".to_owned());
    }
    Ok(ChessMove {
        from: squares[0],
        to: squares[1],
    })
}

fn normalize_digits(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = match ch {
            '\u{06F0}'..='\u{06F9}' => char::from_u32(ch as u32 - 0x06F0 + '0' as u32).unwrap(),
            '\u{0660}'..='\u{0669}' => char::from_u32(ch as u32 - 0x0660 + '0' as u32).unwrap(),
            _ => ch,
        };
        out.push(mapped);
    }
    out
}

/// Normalized rect of a square within a board region. `Square.rank` 1 is the
/// bottom row (row index 7); file a is the left column. Returns `None` when
/// the square lies outside a non-8x8 board.
pub fn square_rect(board: WatchRect, cols: u32, rows: u32, square: Square) -> Option<WatchRect> {
    if u32::from(square.file) >= cols || u32::from(square.rank) >= rows {
        return None;
    }
    let cell_w = board.w / f64::from(cols);
    let cell_h = board.h / f64::from(rows);
    // rank 0 (rank 1) is at the bottom of the board.
    let col = f64::from(square.file);
    let row_from_top = f64::from(rows - 1 - square.rank as u32);
    Some(WatchRect {
        x: board.x + col * cell_w,
        y: board.y + row_from_top * cell_h,
        w: cell_w,
        h: cell_h,
    })
}

/// Drag source/destination normalized rects for a move. The full cell rects
/// are returned; `alterc_gui::Rect::center` picks the square centers.
pub fn move_drag_rects(
    board: WatchRect,
    cols: u32,
    rows: u32,
    chess_move: ChessMove,
) -> Result<(WatchRect, WatchRect), String> {
    let from = square_rect(board, cols, rows, chess_move.from).ok_or_else(|| {
        format!(
            "source square {} is outside the board",
            chess_move.from.label()
        )
    })?;
    let to = square_rect(board, cols, rows, chess_move.to).ok_or_else(|| {
        format!(
            "destination square {} is outside the board",
            chess_move.to.label()
        )
    })?;
    Ok((from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_profile_requires_calibration_and_validates_title_patterns() {
        let profile = AppProfile::builtin_chess();
        assert!(profile.validate().is_ok());
        assert!(!profile.calibrated());
        assert_eq!(profile.regions.board, None);
        assert!(profile.user_turn("Game 1 | Bahmani - Computer   (White to Move)"));
        assert!(!profile.user_turn("Game 1 | Bahmani - Computer   (Black to Move)"));
        assert!(profile.opponent_turn("Game 1 | Bahmani - Computer   (Black to Move)"));
        assert!(profile.opponent_turn("Game 1 | Bahmani - Computer   Thinking"));
    }

    #[test]
    fn calibration_roundtrips_and_rejects_invalid_rect() {
        let dir = std::env::temp_dir().join(format!(
            "alterc-profile-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let rect = WatchRect {
            x: 0.12,
            y: 0.14,
            w: 0.76,
            h: 0.76,
        };
        let profile = AppProfile::builtin_chess().with_board_region(rect).unwrap();
        assert!(profile.calibrated());
        save_profile(&dir, &profile).unwrap();
        let (loaded, err) = load_chess_profile(&dir);
        assert!(err.is_none());
        assert_eq!(loaded.regions.board, Some(rect));
        let invalid = WatchRect {
            x: 0.9,
            y: 0.9,
            w: 0.4,
            h: 0.4,
        };
        assert!(
            AppProfile::builtin_chess()
                .with_board_region(invalid)
                .is_err()
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn parses_english_and_persian_moves_and_rejects_ambiguous_speech() {
        assert_eq!(
            parse_spoken_move("e2 to e4").unwrap(),
            ChessMove {
                from: Square::parse("e2").unwrap(),
                to: Square::parse("e4").unwrap()
            }
        );
        assert_eq!(parse_spoken_move("e2 به e4").unwrap().compact(), "e2e4");
        assert_eq!(parse_spoken_move("e2e4").unwrap().compact(), "e2e4");
        assert_eq!(parse_spoken_move("pawn e2 e4").unwrap().compact(), "e2e4");
        assert_eq!(
            parse_spoken_move("پیاده e2 به e\u{06F4}")
                .unwrap()
                .compact(),
            "e2e4"
        );
        assert!(parse_spoken_move("e2").is_err());
        assert!(parse_spoken_move("e2 e4 e5").is_err());
        assert!(parse_spoken_move("castle kingside").is_err());
        assert!(parse_spoken_move("e2 e2").is_err());
    }

    #[test]
    fn board_cells_map_to_centers_consistently() {
        let board = WatchRect {
            x: 0.1,
            y: 0.2,
            w: 0.8,
            h: 0.8,
        };
        let a1 = square_rect(board, 8, 8, Square::parse("a1").unwrap()).unwrap();
        let a8 = square_rect(board, 8, 8, Square::parse("a8").unwrap()).unwrap();
        let h1 = square_rect(board, 8, 8, Square::parse("h1").unwrap()).unwrap();
        let h8 = square_rect(board, 8, 8, Square::parse("h8").unwrap()).unwrap();
        assert!((a1.x - board.x).abs() < 1e-9);
        assert!((a1.y + a1.h - (board.y + board.h)).abs() < 1e-9);
        assert!((a8.y - board.y).abs() < 1e-9);
        assert!((h1.x + h1.w - (board.x + board.w)).abs() < 1e-9);
        assert!((h8.x - a8.x).abs() > 0.5);
        assert_eq!(square_rect(board, 8, 8, Square { file: 8, rank: 0 }), None);
        let (from, to) = move_drag_rects(board, 8, 8, parse_spoken_move("e2 e4").unwrap()).unwrap();
        // e2 is on the left edge + 4 cols, 2nd rank from bottom; e4 is two rows higher.
        assert!(to.y < from.y);
        assert!((from.x - to.x).abs() < 1e-9);
        assert!((to.y + 2.0 * from.h - from.y).abs() < 1e-9);
    }

    #[test]
    fn profile_validation_rejects_bad_schema_and_patterns() {
        let mut profile = AppProfile::builtin_chess();
        profile.schema = 2;
        assert!(profile.validate().is_err());
        let mut profile = AppProfile::builtin_chess();
        profile.bundle_id.clear();
        assert!(profile.validate().is_err());
        let mut profile = AppProfile::builtin_chess();
        profile.window_title.user_turn = r"broken\".to_owned();
        assert!(profile.validate().is_err());
        let mut profile = AppProfile::builtin_chess();
        profile.regions.board = Some(WatchRect {
            x: 0.5,
            y: 0.5,
            w: 0.9,
            h: 0.1,
        });
        assert!(profile.validate().is_err());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChessColor {
    White,
    Black,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChessPieceKind {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChessPiece {
    pub color: ChessColor,
    pub kind: ChessPieceKind,
    pub square: Square,
}

/// Parse AX labels such as `black pawn, e5` / `white knight, c6`.
pub fn parse_ax_piece_label(label: &str) -> Option<ChessPiece> {
    let lower = label.to_lowercase();
    let color = if lower.contains("white") || lower.contains("سفید") {
        ChessColor::White
    } else if lower.contains("black") || lower.contains("سیاه") {
        ChessColor::Black
    } else {
        return None;
    };
    let kind = if lower.contains("pawn") || lower.contains("پیاده") {
        ChessPieceKind::Pawn
    } else if lower.contains("knight")
        || lower.contains("اسب")
        || lower.contains("نايت")
        || lower.contains("نایت")
    {
        ChessPieceKind::Knight
    } else if lower.contains("bishop") || lower.contains("فیل") {
        ChessPieceKind::Bishop
    } else if lower.contains("rook") || lower.contains("قلعه") || lower.contains("رخ") {
        ChessPieceKind::Rook
    } else if lower.contains("queen") || lower.contains("وزیر") {
        ChessPieceKind::Queen
    } else if lower.contains("king") || lower.contains("شاه") {
        ChessPieceKind::King
    } else {
        return None;
    };
    // Last square-looking token anywhere in the label.
    let square = label
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .rev()
        .find_map(Square::parse)?;
    Some(ChessPiece {
        color,
        kind,
        square,
    })
}

/// Validate a move against AX-observed pieces (when available): the source
/// square must contain a piece of the side to move. If AX does not expose
/// pieces at all, the check is inconclusive and returns Ok so the calibrated
/// profile drag path can still run. Ambiguity/wrong color asks for clarification.
pub fn validate_move_with_ax_pieces(
    pieces: &[ChessPiece],
    chess_move: ChessMove,
    user_is_white: bool,
) -> Result<(), String> {
    if pieces.is_empty() {
        return Ok(());
    }
    let expected = if user_is_white {
        ChessColor::White
    } else {
        ChessColor::Black
    };
    let Some(source) = pieces.iter().find(|piece| piece.square == chess_move.from) else {
        return Err(format!(
            "The source square {} has no piece in the AX board view; ask the user to repeat the move (board may be stale or still animating).",
            chess_move.from.label()
        ));
    };
    if source.color != expected {
        return Err(format!(
            "{} is a {} piece but it is {}'s turn; ask the user to choose one of their own pieces.",
            chess_move.from.label(),
            if source.color == ChessColor::White {
                "white"
            } else {
                "black"
            },
            if user_is_white { "white" } else { "black" }
        ));
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChessPrompt {
    NotChess,
    /// Mentions chess/play-chess intent without a concrete move; deterministic
    /// skill routing should answer/calibrate without calling the planner.
    SkillWithoutMove,
    /// A concrete move in the prompt (e.g. "e2 to e4").
    Move(ChessMove),
}

/// Classify typed/voice chess prompts independently of voice.hands_free.
/// Opening the Chess app alone remains T0 (`open Chess`), which already has a
/// verifier and never invokes the planner.
pub fn classify_chess_prompt(input: &str) -> ChessPrompt {
    let lower = input.to_lowercase();
    let mentions = lower.contains("chess")
        || lower.contains("شطرنج")
        || lower.contains("国际象棋")
        || lower.contains("象棋");
    if !mentions {
        return ChessPrompt::NotChess;
    }
    if let Ok(chess_move) = parse_spoken_move(input) {
        return ChessPrompt::Move(chess_move);
    }
    // A move may be embedded in a chess instruction ("شطرنج بازی کن e2 به e4").
    let remainder = [
        "chess",
        "شطرنج",
        "بازی",
        "کن",
        "کنیم",
        "کنم",
        "بکن",
        "play",
        "start",
        "with",
        "me",
        "please",
        "لطفا",
        "لطفاً",
    ]
    .iter()
    .fold(lower.clone(), |acc, word| acc.replace(word, " "));
    if let Ok(chess_move) = parse_spoken_move(&remainder) {
        return ChessPrompt::Move(chess_move);
    }
    let play_intent = [
        "play",
        "start",
        "بازی",
        "شروع",
        "بیا",
        "بریم",
        "باز کن",
        "بازکن",
        "العب",
        "ابدأ",
        "بدأ",
        "لعب",
        "开始",
        "下棋",
        "玩",
    ]
    .iter()
    .any(|word| lower.contains(word));
    if play_intent {
        ChessPrompt::SkillWithoutMove
    } else {
        ChessPrompt::NotChess
    }
}

#[cfg(test)]
mod ax_parser_tests {
    use super::*;

    #[test]
    fn parses_ax_piece_labels_and_validates_source_and_turn() {
        let pieces = vec![
            parse_ax_piece_label("white pawn, e2").unwrap(),
            parse_ax_piece_label("black pawn, e5").unwrap(),
            parse_ax_piece_label("black knight, c6").unwrap(),
        ];
        assert_eq!(pieces[0].square, Square::parse("e2").unwrap());
        assert_eq!(pieces[0].color, ChessColor::White);
        assert_eq!(pieces[2].kind, ChessPieceKind::Knight);
        let mv = parse_spoken_move("e2 to e4").unwrap();
        assert!(validate_move_with_ax_pieces(&pieces, mv, true).is_ok());
        let wrong_turn = parse_spoken_move("e5 to e4").unwrap();
        assert!(validate_move_with_ax_pieces(&pieces, wrong_turn, true).is_err());
        let empty_source = parse_spoken_move("d2 to d4").unwrap();
        assert!(validate_move_with_ax_pieces(&pieces, empty_source, true).is_err());
        // No pieces exposed: inconclusive, geometry path allowed.
        assert!(validate_move_with_ax_pieces(&[], mv, true).is_ok());
        assert!(parse_ax_piece_label("Save button").is_none());
    }

    #[test]
    fn classifies_chess_prompts_without_hands_free_config() {
        assert_eq!(
            classify_chess_prompt("بیا شطرنج بازی کنیم"),
            ChessPrompt::SkillWithoutMove
        );
        assert_eq!(
            classify_chess_prompt("play chess with me"),
            ChessPrompt::SkillWithoutMove
        );
        match classify_chess_prompt("شطرنج بازی کن e2 به e4") {
            ChessPrompt::Move(mv) => assert_eq!(mv.compact(), "e2e4"),
            other => panic!("expected move, got {other:?}"),
        }
        assert_eq!(classify_chess_prompt("open Chess"), ChessPrompt::NotChess);
        assert_eq!(classify_chess_prompt("open notes"), ChessPrompt::NotChess);
        assert_eq!(
            classify_chess_prompt("باز کن شطرنج"),
            ChessPrompt::SkillWithoutMove
        );
        assert_eq!(
            classify_chess_prompt("العب شطرنج معي"),
            ChessPrompt::SkillWithoutMove
        );
        assert_eq!(
            classify_chess_prompt("开始下棋"),
            ChessPrompt::NotChess,
            "Chinese without chess mention stays outside the Chess skill"
        );
        assert_eq!(
            classify_chess_prompt("开始国际象棋"),
            ChessPrompt::SkillWithoutMove
        );
    }
}
