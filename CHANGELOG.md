# Changelog

All notable changes to this project are documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Shogi Lessons, beside Chess Lessons and Go Lessons: thirteen one-move lessons on a real
  board covering how every piece moves, promotion, the dragon and horse, capturing and
  dropping pieces, the pawn drop rules, check and checkmate. A wrong move is taken back,
  and Hint and Show solution work as in the other lessons.
- Shogi positions can be read from SFEN, the standard notation for shogi positions.

### Fixed

- In Shogi, clicking the opponent's hand no longer picks up the same kind of piece from
  your own hand.

## [2.0.0] - 2026-12-25

### Added

- Installers alongside the archives: a Windows setup program that installs for the
  current user with Start-menu shortcuts and an uninstaller, a .deb package and a Flatpak
  bundle for Linux x86-64 and ARM64, and an unsupported macOS app for Apple silicon.
- A search box on Home (Ctrl+F jumps to it) that lists matching games as you type, by
  name, kind of game or category, best matches first; Enter opens the top one.
- Favorites: a Favorite toggle at the top of every game and on each game tile's
  right-click menu, a Favorites tile on Home, and Back from a game opened there (or from a
  search) returns to it. Favorites are saved between sessions.
- Kanji on the Shogi pieces, chosen in Settings: the kanji of a traditional set with a
  small English name below (the new default), the kanji alone, or the English letters as
  before. The sixteen kanji come from a 7 KB subset of Noto Serif JP (SIL Open Font
  License) embedded in the program, and the Shogi help lists them.
- An Arcade category with three real-time games on a shared game loop that turns elapsed
  time into fixed steps and pauses on P, on losing window focus and when a saved game
  reopens. Snake: steer a growing snake to 30 apples, speeding up as it eats. Brick
  Breaker: bounce a ball off a paddle steered by the mouse or keys to clear a wall of 60
  bricks with three balls, aiming by where the ball lands on the paddle. Block Drop:
  slide, turn (with wall kicks) and drop shapes of four squares to clear 40 rows, with a
  landing outline, the next shape shown and faster falls each level. Each counts a win or
  loss and keeps a best score.
- Tournaments in every two-player board game: choose Tournament beside the computer levels
  to play Easy, Medium and Hard in a row. A win moves on to the next round, a loss starts
  over from Easy and a draw or unfinished game replays the round, with the round and what
  comes next in the status bar. Stats counts tournaments won under a new Titles column,
  and two achievements reward them: Champion (win one) and Grand champion (win one in five
  different games).
- Network play for Hearts, Poker (Five-Card Draw) and Texas Hold 'em: people on different
  computers of the local network share a table, with the computer playing every empty seat
  and taking over for anyone who leaves. The host's computer holds the real game, checks
  every pass, play, bet and draw, and sends each player only a view with their own cards
  (plus any hands shown down), turned so their seat is at the bottom; the others send back
  just their choices, each tied to the view it was chosen from so a repeated click never
  acts twice. Hearts passing now waits for every seat, and a poker host who runs out of
  chips can keep dealing for the others.
- Chess Lessons and Go Lessons (Board): interactive first-game tutorials. Each is a
  short course of one-move lessons on a real board, with the rule explained above it and
  the task in the status bar: fourteen for chess (how each piece moves, pawn captures,
  promotion, castling, en passant, check, getting out of check and checkmate) and ten for
  Go (liberties, capturing groups, atari, running away, edges, the suicide and ko rules,
  two eyes and territory). A move that misses the point is taken back; Hint frames a
  right move and Show solution plays one. Both courses share one lesson engine.
- Go Problems (Brain): eight life-and-death problems on the basic eye shapes (three in
  a row, the bent three, the pyramid four and the bulky five), to kill and to live, each
  set in a different corner. Black plays inside a shaded area and White answers with its
  toughest defense. A search checks every move: a kill ends with the capture and life
  with two eyes that can never be filled (Benson's test of unconditional life). Hint and
  Show solution work as in Chess Puzzles.
- Chess Puzzles (Brain): 300 mate-in-two positions. Play the one first move that forces
  checkmate, see the computer's toughest defense, then mate. Wrong moves are taken back
  and explained; Hint frames the next solution move and Show solution plays it out.
  Positions where Black mates are shown from Black's side. The puzzles come from games
  between computer players, kept only when exactly one first move forces mate and none
  mates at once; the `mate_in_two` example regenerates them.
- Euchre, with you and a computer partner against two computers: a 24-card deck, the
  right and left bowers, ordering up the turned card or naming trump in a second round
  (the dealer must name one), going alone while your partner sits out, and a game to 10.
  The makers score 1 for three or four tricks, 2 for all five and 4 for all five alone;
  euchred makers give the other team 2. The computers value each trump suit by its
  bowers, trumps, side Aces and voids, and Hint shows their call, discard or card for you.
- Spades, with you and a computer partner against two computers: bid Nil or 1 to 13
  tricks, follow suit with spades as trump (they cannot be led until one is played), and
  score 10 a trick bid when your team makes its bid, 1 a bag for each extra trick, 100 for
  a Nil kept, and lose 100 for every ten bags. The first team to 500 wins. The computers
  bid from Aces, guarded honors and spade length, play low behind a partner who has the
  trick, cover a partner's Nil, and duck when they bid Nil themselves; Hint shows their
  choice of bid or card for you.

### Changed

- The computer now waits half a second before answering a move in the two-player board
  games and Backgammon, so your own move is seen landing before the reply.

## [1.2.0] - 2026-12-25

New: fourteen more games (Pyramid, Three Peaks, Gin Rummy, Cribbage, Nine Men's Morris,
Gomoku, Hex, Dominoes, Killer Sudoku, Kakuro, Slitherlink, Number Merge, Anagram and Letter
Grid), for 49 in all, plus a built-in dictionary, save and resume, sound effects, hints
across most games, color-blind friendly colors, animations, game controllers and screen
reader labels.

### Added

- Pyramid, a new solitaire: clear a pyramid of 28 cards by removing uncovered pairs that
  add up to 13, and Kings on their own, with the top card of the waste pile in play too.
  The stock can be gone through three times. It has Undo, a Hint (a King, then a pair in
  the pyramid, then one with the waste card, otherwise a draw), keyboard and controller
  play, and screen reader labels for every uncovered card.
- Three Peaks, a new solitaire: play face-up cards one rank above or below the waste card
  (Kings and Aces touch) to clear three overlapping peaks of 28 cards, turning a stock
  card when nothing plays. Each play scores the length of the run it extends. Covered
  cards stay face down until freed, and the Hint starts the longest run the face-up cards
  allow, so it never peeks.
- Gin Rummy against the computer: draw from the stock or take the discard, form sets and
  runs, and knock with 10 or less deadwood, or go gin with none. The defender lays off on
  the knocker's melds; undercuts and gin earn 25 extra, and the game runs to 100. Your
  hand is grouped into melds with the deadwood raised. The computer takes a discard only
  when it lowers its deadwood and avoids discarding cards it has seen you collect; Hint
  shows its choice for your hand. Stats count each hand.
- Cribbage against the computer, to 121: lay two cards away into the crib, peg fifteens,
  thirty-ones, pairs, runs and the last card in the play, then count each hand and the
  crib in the show. The commentary explains every point. The computer keeps the four
  cards that score best on average over every starter it might see; Hint shows its pick
  for your hand.
- Nine Men's Morris, against the computer, a second player or over the network: place
  nine pieces each, then slide them along the lines, flying anywhere once down to three.
  Every mill of three removes an opposing piece, and the pieces a mill may take are ringed
  for you to choose. Hard searches seven moves ahead. Hint frames the suggested move and
  capture.
- Gomoku, against the computer, a second player or over the network: take turns placing
  stones on a 15 x 15 grid until someone has five or more in a row. The computer keeps a
  running count of every five-point line on the board and searches only the dozen most
  promising points, so Hard looks seven moves ahead in a few hundredths of a second.
- Hex, against the computer, a second player or over the network: Red joins the top and
  bottom of an 11 x 11 rhombus of hexagons, Blue the left and right, and the winning chain
  is ringed. The computer takes or blocks a winning cell at once, and otherwise plays the
  cell that most often belongs to the winner of random games played out to a full board,
  on every core at once: 300,000 such games on Hard.
- Dominoes against the computer, the Draw game with a double-six set: match the ends of
  the line, draw from the boneyard when nothing fits, and pass once it is empty. Going
  out scores the other hand's pips; a blocked hand scores them for the lighter hand; the
  game runs to 100. Doubles lie crosswise and long lines wrap to fit. The computer sheds
  heavy tiles, keeps numbers it can follow and leaves ends it has seen you unable to
  match; Hint shows its choice for your hand.
- Killer Sudoku: a 9x9 Sudoku split into dashed cages that show the sum of their digits,
  with no digit repeated in a cage. A cage-aware solver keeps giving away squares only
  until the puzzle has one solution, so most start with fewer than five digits filled
  in. A full cage that repeats a digit or misses its sum shows its sum in red.
- Kakuro in 5x5, 7x7 and 8x8: runs of white squares across and down must hold different
  digits adding up to the clues in the dark squares beside them. Patterns are
  point-symmetric with every run two squares or longer, and a few squares are given only
  where the clues alone would allow two answers. It shares the Sudoku board's pencil
  marks, hints, keyboard play and undo.
- Slitherlink in 5x5, 7x7 and 10x10: draw one closed loop along the dotted grid so each
  number counts the loop's sides around its square. Click an edge to draw a line, again
  to cross it out; puzzles always have one solution, clues that are broken turn red and
  the loop turns green when solved. Hint fixes or adds one edge of the answer.
- Number Merge in 4x4, 5x5 and 6x6: slide every tile at once with the arrow keys, W A S D
  or a swipe, and join equal tiles until one reaches 2048. Tiles shade from blue to gold
  as they grow, the newest tile is outlined, and the best score carries over to new
  games. Hint draws an arrow for the slide a short look-ahead rates best; following it
  alone reaches 2048 in most games.
- Anagram: spell words of three or more letters from seven scrambled tiles, by typing or
  clicking. The words to find are listed by length as blanks; finding one that uses all
  seven letters wins, and rarer real words score as bonus words. Shuffle, a Hint that
  shows one more letter of the shortest missing word, and Give up to see every answer.
- Letter Grid in 4x4 and 5x5: trace words through neighboring tiles, across, down or
  diagonally, by dragging or typing, before a three-minute clock runs out (it pauses while
  the window is in the background). Reach a points goal to win; longer words score far
  more, rarer words count as bonus words, and the end of the round shows every word.
  Hint marks the first two tiles of a word not yet found.
- A built-in English dictionary for the word games, derived from SCOWL (word lists by
  Kevin Atkinson), with common and rarer words graded apart and slurs left out.
- Scoring for Solitaire, chosen beside Draw 1 and Draw 3. Standard awards points for
  cards sent to foundations, waste cards played and cards turned up, and charges for
  turning the waste over (100 in Draw 1, 20 in Draw 3). Vegas costs $52 a deal and pays
  $5 a foundation card, allows one pass through the stock in Draw 1 and three in Draw 3,
  and carries the money from deal to deal. Undo takes the points back, and games saved
  before this version load with Standard scoring.
- Save and resume: leaving an unfinished game, or closing the app, saves it, and opening
  that game again picks up where it was left, timer and undo history included. Each game
  keeps one saved game; daily challenges and network games are not saved, and a resumed
  game deals and rolls from fresh random numbers. Timers that pace computer turns, and
  animations under way, start afresh, since the app's clock restarts each session.
- Sound effects, made in code: a knock for each piece or tile placed, a snap for each card
  played, and a chime, falling notes or level notes for a win, loss or draw. Settings has a
  switch to turn them off; with no sound device the game plays on silently.
- Color-blind friendly colors (Settings): a four-color deck with a color per suit, and
  Okabe-Ito colors, which stay distinct under the common kinds of color blindness, for
  Code Breaker pegs and Minesweeper numbers. Word Guess, Hangman and Sea Battle already
  use blue and orange, so they need no change.
- Animations: in Chess, Shogi and Checkers the moved piece glides to its square (hop by
  hop for a multiple jump in Checkers), in Go the stones a move captures fade away, and in
  Solitaire and FreeCell moved cards slide to their new place, drops included. They follow
  the Play animations setting.
- Move history: Chess, Shogi and Go list the moves played beside the board (Go names
  points by column letter and row, such as C7). Clicking a move shows the position after
  it, and Back to the game, or clicking the latest move, returns to play; no move can be
  made while looking back.
- Hint for the nine two-player board games (Tic-Tac-Toe, Connect Four, Chess, Shogi,
  Reversi, Checkers, Mancala, Dots and Boxes and Go): it runs the computer's Hard search
  for the side to move and frames the suggested move in green until a move is made. Go
  marks a suggested pass on its Pass button. Network games have no hints.
- Hint for Tower of Hanoi (the next move of the shortest solution, from any position),
  Lights Out (a light from the fewest presses that clear the board) and the sliding
  puzzle (the next slide of a plan that places the tiles one at a time; it stays in use
  while followed). The hint shows until the next move.
- Hint for Solitaire (a card to a foundation, a run that uncovers a hidden card, the
  waste card onto the table, or a draw when a hidden card could play), Spider (a run
  onto its own suit, a run that uncovers a hidden card, emptying a column, or a deal)
  and FreeCell (the
  next move of a winning line, worked out in the background; it solves 99 of the first
  100 deals and says so when it finds none).
- Hint for Nonograms (puts a wrong square right, or fills in one more, counting hints
  like Sudoku), Word Search (marks the first letter of a word still to find), Code
  Breaker (fills in a guess that fits every answer so far and leaves the fewest codes;
  following it always wins within six guesses) and Minesweeper (marks a square the
  numbers prove safe, never peeking at the mines, or says a guess is needed).
- Hint for Word Guess (types in the listed word that fits every clue and splits the rest
  best; following it always finds the word) and Hangman (frames the letter most words
  that fit the board hold, judged only from what the guesser sees; typed-in words get
  the most common English letters).
- Hint for Backgammon (frames the step that leads to the best-scoring play for the dice,
  judged as the computer judges it) and Five Dice (frames the Roll button, the dice the
  computer would keep, or the row it would score).
- Hint for Crazy Eights (the card to play, the suit to name, or Draw), Hearts (the three
  cards to pass, then the card to play), Go Fish (the rank to ask for, and whom, from the
  asks everyone has heard), Sea Battle (a square to fire at, following up hits) and both
  poker games (a steady bet from your chance of winning, with no bluffing, filled into the
  raise box; in Five-Card Draw it also picks the cards to swap). Each judges only from
  what you can see. War has no choices to make and Memory Match is about remembering, so
  neither has a hint. Undo stays out of games where taking a move back would show what
  should stay unknown (the card games against the computer, Blackjack, Five Dice, Sea
  Battle, Minesweeper, Memory Match, Word Guess and Hangman); Backgammon undoes steps only
  within the current roll.
- Screen reader labels: every square, card, pile, peg, die and pit the keyboard
  highlight can reach now tells screen readers what is on it (and whether it is picked up,
  playable or the hint), with the highlighted one marked selected. Sudoku and Math Sudoku
  squares, sliding tiles, Word Guess and Code Breaker rows, the Hangman word, Blackjack
  hands, the Hearts trick, the poker board and every seat panel are labelled as well.
  Cards are written out in full, such as "Queen of hearts", in labels and commentary.
- A Recent chart on the stats screen shows each game's last 30 results, oldest first:
  wins rise in blue above a line, losses drop in red below it and draws are gray marks on
  it, so the direction alone tells them apart. Hovering a bar names its result and screen
  readers hear the run in words. Results from before this version are not in the chart.
- Copy SGF in Go puts the game on the clipboard in SGF, the format Go programs share
  (board size, komi, area scoring, the players, the result and every move), as Copy PGN
  already does for Chess.
- LAN play for Backgammon. The host picks a seed for each game's dice and sends it, so
  both computers roll the same numbers; the host plays White, and the opening roll decides
  who moves first, as usual. The doubling cube setting is fixed once the two connect, and
  a guest's New game asks the host to deal one. Network games have no hints.
- Game controllers: the D-pad or left stick moves the keyboard highlight, A acts like
  Enter, X like F, B like Escape (back), and the shoulder buttons like Tab and Shift+Tab,
  so every screen and board works with a controller. Controllers plugged in while the
  app runs are picked up too.

### Changed

- Building on Linux now also needs ALSA's development files (`libasound2-dev`), for sound,
  and udev's (`libudev-dev`), for game controllers.

## [1.1.0] - 2026-12-24

New: LAN play for nine two-player board games, a daily challenge, achievements, card backs
and board themes, and five more games (Word Guess, Five Dice, Sea Battle, Go 9 x 9 and Tile
Pairs), for 35 in all.

### Changed

- Hangman's Help now names the blue and orange key colours it uses.
- The two-player board games share one wording for turns and results ("Your turn (White)",
  "The computer wins!"), so Chess and Shogi now say "Your turn" instead of "Your move".

### Added

- LAN play for Chess, Shogi, Checkers, Reversi, Connect Four, Go, Mancala, Dots and Boxes
  and Tic-Tac-Toe: choose LAN, then Host on one computer and Join with the address shown on
  the other. The host moves first, the board turns around for the second player in Chess,
  Shogi and Checkers, and New game on either side restarts both. Moves travel as short
  checked text lines over TCP, and anything unexpected ends the connection.
- Daily challenge (Daily on the home screen): one Medium Sudoku, one Intermediate
  Minesweeper board and one draw-one Solitaire deal per day, the same for everyone,
  starting at midnight UTC. Winning today's deal marks it done and extends a streak, kept
  with the best streak between sessions.
- Achievements (from the home screen): eleven goals across games, such as winning a game
  in every category, every card game, 10 in a row, or all three daily challenges on one
  day. Each is earned once, dated, kept even if stats are reset, and announced with a
  short notice.
- Tile Pairs (Logic Puzzles): a tile-matching solitaire. Clear 84 tiles stacked in four
  layers by removing matching pairs of free tiles. Every deal can be cleared, and Shuffle
  rearranges the tiles left so they still can. Faces are original: blue circles, orange
  squares and green diamonds with 1 to 7 pips.
- Go (Board Games): 9 x 9 Go with captures, the ko rule, area scoring and 7.5 komi,
  against a second player or a computer that searches with thousands of random games
  (Monte Carlo tree search) spread over every CPU core.
- Sea Battle (Board Games): find and sink the computer's hidden fleet of five ships on a
  10 x 10 sea before it sinks yours. Hits are crosses and misses dots; the computer hunts
  on a checkerboard pattern and follows up its hits.
- Five Dice (Board Games): roll five dice up to three times a turn, keeping any between
  rolls, and score them in one of thirteen rows against a computer opponent; 35 bonus
  points for 63 in Ones to Sixes. The computer plays its turns step by step.
- Word Guess (Word Games): find a hidden five-letter word in six guesses. Each letter is
  marked blue with a bar (right spot), orange with a dot (elsewhere in the word) or grey
  (not in it), and the on-screen keyboard keeps the best mark of every letter.
- Card backs (Navy, Crimson, Forest, Charcoal) and Chess and Checkers board themes (Wood,
  Tournament, Slate, Stone), chosen in Settings and saved.

## [1.0.0] - 2026-12-24

First release: 30 classic card, board, brain, logic and word games, each with Help for
new players, keyboard play, stats, themes and zoom. Downloads: a zip for Windows x86-64,
and a tar.gz and an AppImage for Linux x86-64 and ARM64.

### Added

- Full keyboard play: in every game, arrow keys move a blue highlight between the squares,
  cards, piles or pits you can click, Enter or Space acts on it, and F does a right-click's
  job (flag a mine, mark a nonogram square empty). A mouse click hides the
  highlight again. Each Help window now ends with a Keyboard section.
- Performance benchmarks: one Hard computer move for every board game (all under 2 s; Chess
  and Shogi stop at their 1.5 s limit) and one frame of the busiest screens (under 0.4 ms
  each, far inside the 16.7 ms a 60 fps frame allows).
- A welcome on each game's first launch shows its goal and opens Help with one click;
  Settings has "Show tutorials again".
- Animations, with a "Play animations" switch in Settings (saved): captured Reversi discs
  turn over, Connect Four discs fall into place, and egui's own fades and scrolling follow
  the same switch.

### Changed

- Colourblind-safe colours: Yellow discs in Connect Four carry an inner ring, Memory Match
  pictures use the Okabe-Ito palette (vermilion, blue, bluish green, yellow) instead of red
  and green, and Hangman marks right and wrong guesses blue and vermilion. Card suits were
  already told apart by shape, and the other games by brightness, letters or shape.
- Connect Four on Hard looks 11 moves ahead instead of 12, so its slowest reply drops
  from about 1.4 s to 0.5 s.
- A Stats screen (from the home screen) lists each game's played, won, lost and drawn
  counts, win rate, current and best win streak, saved between sessions, with a reset per
  game and a confirmed Reset all. Every game reports how it ended; a result is counted
  once, so undoing a finished game and finishing it again does not count twice.
- Word Search is playable: themed puzzles generated in three sizes (10 x 10 with 8 words,
  13 x 13 with 12, 16 x 16 with 16), words running in all eight directions and crossing
  where letters match. Drag across a word or click its two ends; found words keep a
  translucent band and are crossed off the list. Every game in the catalog is now
  playable, so the "Coming soon" placeholder is gone.
- Hangman is playable: words from eight built-in categories (or any), or a secret word
  typed in by a second player, guessed by clicking the on-screen keyboard or typing.
  The gallows gains a part for each of six misses, guessed keys turn green or red, and a
  loss reveals the missing letters.
- Poker (Five-Card Draw, 2 to 6 players) and Texas Hold 'em (2 to 9 players) are playable
  against computers, hand after hand from 1000 chips each until one player holds them all.
  Draw has antes, a betting round, a draw of up to three cards and a second round; Hold
  'em has blinds that follow the dealer button (the heads-up dealer posts the small
  blind) and the pre-flop, flop, turn and river rounds. Both handle all-ins and side
  pots, split ties, and turn over the hands still in at the showdown. Bet, raise and
  all-in buttons sit above the table, and the commentary tells the story of each hand.
  Hold 'em shows your chance of winning from 20,000 simulated deals spread across every
  core (well under a millisecond). Computers bet from the same kind of simulation, seeing
  only their own cards, mix in the odd bluff, and in Draw keep pairs, draw to flushes and
  open-ended straights, and stand pat on a straight or better. Seat panels can now show
  cards face up.
- Hearts is playable against three computers: passing left, right, across and holding in
  turn, the 2 of clubs opening, no points on the first trick, hearts broken before they
  lead, the queen of spades, shooting the moon, and a game to 100. Legal cards rise, a
  refused card is explained, and each finished trick stays on view with who took it.
  The computers pass the queen and high spades, duck under the winning card and shed
  the queen when void. The seat table's panel and hand painting are now free functions,
  so tables laid out differently can share them.
- Blackjack is playable from a four-deck shoe with a $1000 bank: bets in steps of $10,
  hit, stand, double and split (up to four hands, split Aces take one card), a dealer
  who checks for blackjack and stands on every 17, 3 to 2 blackjacks, and Reset bank
  when you run dry. Show hints marks the basic-strategy move.
- Crazy Eights is playable with 2 to 4 players: match the suit or rank, eights are wild
  and name the suit to follow, draw until you can play, pass once the stock is empty, and
  a blocked hand goes to the lowest count. Playable cards rise out of your hand, the
  winner of each hand scores the cards left in the others (50 per eight), and scores
  add up hand after hand. The computer follows suit before spending an eight and names
  its longest suit. Go Fish and Crazy Eights share the seat table: computer panels, the
  stock, commentary and your hand; computer seats wait a full beat after your turn.
- Go Fish is playable with 2 to 4 players (you and up to three computers): asking by
  rank, fishing from the pond with another turn for a lucky catch, books of four,
  refilling an empty hand, and a running commentary that hides other players' draws.
  The computer remembers which ranks each player has asked for. Automatic actions
  (auto-complete, War's auto-play and computer turns) share one pacing helper.
- War is playable against the computer: wars with three cards face down (fewer when a
  pile runs short), the face-down cards fanned under each new flip, a caption naming who
  took how many cards, and auto-play at 1 to 30 rounds a second. Won cards go to the
  bottom in a random order, so every game ends.
- Spider Solitaire is playable with 1, 2 or 4 suits: same-suit runs move together,
  finished King-to-Ace runs leave the table, rows are dealt from the stock once every
  column holds a card, and the score starts at 500, losing 1 per move and gaining 100
  per run. Undo covers moves and deals. Klondike and Spider share the tableau column
  type and its painting.
- FreeCell is playable with numbered deals (replay any deal by its number), supermoves
  limited by the empty free cells and columns, a status message explaining why a run is
  too long, undo and auto-complete once every column is in order. Klondike and FreeCell
  share the table grid, column fanning and card dragging.
- Shogi is playable against the computer (Easy, Medium, Hard) or a second player, with
  the full rules: drops from hand, optional and forced promotion, the two-pawn and
  pawn-drop-mate rules, fourfold repetition and the perpetual-check loss. Pieces are
  tiles pointing at the opponent (Gote's turned around), promoted pieces are marked in
  red, and moves are listed in Western notation. The move generator matches the
  published perft counts to depth 4.
- Chess and Shogi share one search: iterative deepening alpha-beta with quiescence,
  killer moves and a time limit, split across CPU cores.
- Chess is playable against the computer (Easy, Medium, Hard) or a second player, with
  every rule: castling, en passant, promotion with a piece choice, check, checkmate,
  stalemate, threefold repetition, the 50-move rule and insufficient material. The move
  generator runs on bitboards and matches the published perft counts for five standard
  test positions. Moves are listed in standard notation and Copy PGN puts the game on
  the clipboard. The computer searches with iterative deepening, alpha-beta, capture
  ordering and quiescence on every core; Hard thinks for up to 1.5 s a move.
- Backgammon is playable against the computer (Easy, Medium, Hard) or a second player:
  opening roll, hitting and the bar, bearing off, the use-both-dice and larger-die rules,
  step-by-step moves with undo until Done, gammons and backgammons, an optional doubling
  cube and a running score. Hard averages the opponent's best reply over all 21 rolls in
  under 15 ms.
- Dots and Boxes is playable on boards of 3x3 to 8x8 boxes against the computer (Easy,
  Medium, Hard) or a second player, with a preview of the line under the pointer, claimed
  boxes in the owner's color, the last line in gold, and undo. The computer plays a
  chain-aware strategy: Hard solves the endgame of chains and loops exactly and declines
  the last two boxes of a chain when that keeps control. Every move takes under 15 ms.
- Two-player games can supply their own move choice in place of the alpha-beta search.
- Mancala (Kalah rules) is playable against the computer (Easy, Medium, Hard) or a second
  player: extra turns, captures, the end-of-game sweep, seeds drawn in each pit with their
  counts, a marker where the last seed landed, and undo. Hard searches 16 moves ahead in
  under 0.2 s.
- Checkers is playable against the computer (Easy, Medium, Hard) or a second player:
  forced captures with movable pieces ringed, multi-jumps, kings, the 40-move draw rule,
  last-move path and undo. Hard searches 10 moves ahead in under 0.4 s.
- Reversi is playable against the computer (Easy, Medium, Hard) or a second player, with
  legal-move hints, a last-move marker, automatic passes and undo. Move generation runs
  on bitboards and matches the published move counts to depth 7; Hard searches 8 moves
  ahead in under 0.3 s.
- Shared turn manager for two-player games: undo history, the computer's turn and its
  background search, used by every two-player board game.
- Connect Four is playable against the computer (Easy, Medium, Hard) or a second player,
  with falling-disc animation, a preview disc, the winning line ringed, and undo. The
  board is a pair of bitboards; Hard searches 12 moves ahead in under 0.6 s.
- Computer opponents think on a background thread, so the window keeps drawing and
  animating during long searches.
- Nonograms are playable: 8 built-in pictures from 5x5 to 20x20 plus random puzzles at
  5x5, 10x10, 15x15 and 20x20. Every puzzle is checked to be solvable line by line (so
  its solution is unique). Click or drag to fill or mark, faded clues for finished
  lines, and one undo step per drag.
- Memory Match is playable on 4x4, 6x6 and 8x8 boards, solo (turns and time) or for two
  players taking turns. 32 painted pictures from 8 shapes in 4 colors.
- Code Breaker is playable: 4 pegs from 6 colors in 10 guesses, with black and white
  feedback, keyboard entry, and a letter on every peg so colors are not told apart by
  hue alone.
- Shared game stopwatch, used by Minesweeper and Memory Match.
- Minesweeper custom boards: any width and height from 5 to 50 and any mine count that
  leaves room for the safe opening.
- Math Sudoku is playable from 4x4 to 9x9: cages with +, -, x and / targets, red labels
  on full cages that miss, pencil marks, hints and undo. Every puzzle has exactly one
  solution; a 9x9 takes about 7 ms to generate on average and under 0.1 s at worst.
- Sudoku is playable at Easy, Medium, Hard and Expert. Every generated puzzle has exactly
  one solution (about 0.3 ms to make an Expert one). Pencil marks, a digit pad, keyboard
  entry, red highlighting of repeated digits, a Hint button and unlimited undo.
- Shared number-entry board for grid puzzles: selection, digit pad, pencil marks and
  conflict checks, ready for Math Sudoku.
- Logic puzzles are playable: Lights Out (5x5, always solvable), the 15 Puzzle (3x3, 4x4
  or 5x5; click or arrow keys; always solvable) and Tower of Hanoi (3 to 8 disks, with the
  fewest possible moves shown). All three support unlimited undo.
- Tic-Tac-Toe is playable against the computer (Easy, Medium, Hard) or a second player,
  with undo. Hard plays perfectly and never loses.
- Shared AI engine: minimax with alpha-beta pruning, root moves searched in parallel with
  rayon, extra-turn support, and difficulty levels mixing search depth with random moves.
- Shared opponent picker for two-player games.
- Minesweeper is playable: Beginner, Intermediate and Expert boards, a safe first click
  that always opens an area, flags, chording, a mine counter and a timer.
- Shared square-grid layout for grid games, scaled to fit and centered in the window.
- Solitaire (Klondike) is playable: Draw 1 and Draw 3, drag-and-drop and click-to-move,
  unlimited undo, automatic finish once every card is face up, and seeded deals.
- Card engine: suits, ranks, cards and decks with reproducible seeded shuffles.
- Poker hand evaluator for 5 to 7 cards, verified against all 2,598,960 five-card hands
  and benchmarked with criterion (about 20 ns per seven-card hand).
- Card faces and backs drawn as vector shapes, sharp at every zoom level.
- Launcher shell: home screen with five category tiles, category screens with game tiles,
  and a game screen with Back, New game, Undo, Help and a status bar.
- Game catalog of 30 games (including Shogi), each with a Help window covering the goal,
  setup, rules, scoring and tips. Games show a "Coming soon" placeholder until built.
- Ctrl+scroll-wheel zoom (50% to 300%), alongside Ctrl+= and Ctrl+-.
- Themes: Dark (default), Light, Dark Blue and Gray.
- Settings screen for theme and zoom; settings are saved between runs.
- Escape goes back a screen, and closes the Help window first when it is open.
- Cargo workspace with the `gameforge` app crate and the `gameforge_core` engine crate.
- A window that shows the app name and version, built with eframe 0.38.
- Application icon: embedded in the Windows executable, and set as the window icon on all platforms.
- `egui_kittest` tests for the window contents and window options.
- CI: format, Clippy and tests on Windows x86-64, Linux x86-64 and Linux ARM64.
- README, CHANGELOG and dual MIT / Apache-2.0 license.
