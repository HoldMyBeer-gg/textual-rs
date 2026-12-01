# Kitty placeholder repair (`mend`)

Development note for the pixel images work (planned 0.6.0). Written by the
weather-tui session from a live Kitty trial; this is the only copy, since
weather-tui dropped its own image code to use only what textual-rs provides.
Unit tested there, never run live.

## Problem

ratatui-image's Kitty renderer uses Unicode placeholders. It puts the row,
column and image id diacritics only on the first placeholder of each row; the
other cells are a bare placeholder that means "next column". When text is
drawn over a few cells in the middle of a row, the first placeholder after the
text has no column to continue from, and Kitty blanks the rest of that row.

## Fix

After text is drawn, give the first placeholder after each break the full
form: `U+10EEEE`, the row mark copied from the row's first cell, the column
mark for its own x from Kitty's rowcolumn-diacritics table, and the id mark
copied from the row's first cell.

`PLACEHOLDER` is `'\u{10EEEE}'`. `MARKS` is Kitty's rowcolumn-diacritics table
as `[char; 297]`, index n = row or column n. ratatui-image has it as the
private `DIACRITICS` in `src/protocol/kitty.rs` (MIT); copy it with
attribution or take it from Kitty's own `rowcolumn-diacritics.txt`.

```rust
pub fn mend(buf: &mut Buffer, rect: Rect) {
    for y in rect.top()..rect.bottom() {
        let lead: Vec<char> = match buf.cell((rect.x, y)) {
            Some(cell) => cell.symbol().chars().collect(),
            None => continue,
        };
        // placeholder, row mark, column mark, picture mark
        if lead.len() < 4 || lead[0] != PLACEHOLDER {
            continue;
        }
        let (row_mark, picture_mark) = (lead[1], lead[3]);
        let mut in_run = true;
        for x in rect.left() + 1..rect.right() {
            let Some(cell) = buf.cell_mut((x, y)) else {
                break;
            };
            let is_picture = cell.symbol().starts_with(PLACEHOLDER);
            if is_picture && !in_run {
                if let Some(&col_mark) = MARKS.get((x - rect.x) as usize) {
                    let symbol: String = [PLACEHOLDER, row_mark, col_mark, picture_mark]
                        .iter()
                        .collect();
                    cell.set_symbol(&symbol);
                }
            }
            in_run = is_picture;
        }
    }
}
```

## Tests it had

1. Fill three rows of a 12-wide buffer the way ratatui-image leaves them:
   first cell = `PLACEHOLDER + MARKS[y] + MARKS[0] + id mark`, the rest a bare
   `PLACEHOLDER`. `set_string("hey")` at (4, 1), call `mend`, then assert:
   - (4, 1) is still `"h"`
   - (7, 1) is `PLACEHOLDER + MARKS[1] + MARKS[7] + id mark`
   - (8, 1) and (3, 1) are still a bare `PLACEHOLDER`
   - row 0 is unchanged
2. A row of plain text is left exactly as it was.

## Limits

- Assumes the picture starts at `rect.x` with column 0 there.
- Assumes the row's first cell was not overwritten. If an overlay covers
  column 0, the row and id marks have to come from somewhere else (the
  widget knows its own image id and row).
- `rect` must be the picture's own rectangle, since the column mark is
  `x - rect.x`.
- Unit tested only; confirm live in Kitty (deck-crab offered to).
