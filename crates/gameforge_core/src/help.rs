//! Help content for every game: goal, setup, rules, scoring and tips for new players.
//!
//! The text is static data compiled into the binary, so opening a Help window never touches
//! the file system. Controls are filled in as each game's user interface is built.

/// Instructions for one game, shown in the shared Help window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpContent {
    goal: &'static str,
    setup: &'static [&'static str],
    how_to_play: &'static [&'static str],
    controls: &'static [&'static str],
    scoring: &'static [&'static str],
    tips: &'static [&'static str],
}

/// One titled section of a Help window, such as "How to play".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpSection {
    /// Section heading.
    pub title: &'static str,
    /// Paragraphs or steps in reading order.
    pub lines: &'static [&'static str],
    /// `true` when the lines are steps that should be numbered.
    pub numbered: bool,
}

impl HelpContent {
    /// One-sentence description of how to win.
    #[must_use]
    pub const fn goal(&self) -> &'static str {
        self.goal
    }

    /// The non-empty sections after the goal, in display order:
    /// Setup, How to play, Controls, Scoring, Tips.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::GameId;
    ///
    /// let help = GameId::TicTacToe.info().help();
    /// let titles: Vec<_> = help.sections().map(|section| section.title).collect();
    /// assert_eq!(titles.first(), Some(&"Setup"));
    /// ```
    pub fn sections(&self) -> impl Iterator<Item = HelpSection> {
        [
            HelpSection {
                title: "Setup",
                lines: self.setup,
                numbered: false,
            },
            HelpSection {
                title: "How to play",
                lines: self.how_to_play,
                numbered: true,
            },
            HelpSection {
                title: "Controls",
                lines: self.controls,
                numbered: false,
            },
            HelpSection {
                title: "Scoring",
                lines: self.scoring,
                numbered: false,
            },
            HelpSection {
                title: "Tips",
                lines: self.tips,
                numbered: false,
            },
        ]
        .into_iter()
        .filter(|section| !section.lines.is_empty())
    }
}

/// Betting buttons, shared by both poker games.
const POKER_BET_CONTROLS: &str = "On your turn to bet, use the buttons above the table: Fold, \
    Check or Call, set an amount and press Bet or Raise, or go All in.";

/// Reading the poker table, shared by both poker games.
const POKER_TABLE_CONTROLS: &str = "Each panel shows a player's chips and bet this round; (D) \
    marks the dealer. The middle of the table tells the story of the hand, newest line first, \
    and cards still in are turned over at the showdown. Press Next hand to deal again.";

/// Hand rankings shared by both poker games, strongest first.
const POKER_HAND_RANKINGS: &str = "Hands rank from strongest to weakest: royal flush, straight \
     flush, four of a kind, full house, flush, straight, three of a kind, two pair, one pair, \
     high card.";

pub(crate) const KLONDIKE: HelpContent = HelpContent {
    goal: "Move all 52 cards onto the four foundations, building each suit up from Ace to King.",
    setup: &[
        "Seven columns are dealt holding 1 to 7 cards. Only the top card of each column is face up.",
        "The other 24 cards form the stock.",
    ],
    how_to_play: &[
        "Build columns downward in alternating colors, such as a red 9 on a black 10.",
        "Move a face-up run of cards as one unit when its top card fits the target column.",
        "Only a King, or a run starting with a King, may fill an empty column.",
        "When a face-down card is uncovered, it turns face up.",
        "Draw from the stock to the waste pile (1 or 3 cards at a time) and play its top card.",
        "Move Aces to the foundations as they appear, then build each foundation up by suit.",
    ],
    controls: &[
        "Click the stock to draw. When it is empty, click it again to turn the waste over.",
        "Drag a card or a face-up run onto another pile to move it.",
        "Click a face-up card to send it to the best legal spot, a foundation first.",
        "Choose Draw 1 or Draw 3 above the table; changing it deals a new game.",
        "Choose Standard or Vegas scoring beside it; changing it deals a new game too.",
        "Once every card is face up and the stock is empty, the game finishes itself.",
    ],
    scoring: &[
        "You win when all four foundations reach King.",
        "Standard: 10 points for each card sent to a foundation, 5 for each waste card \
         played to the table and for each card turned face up, less 15 for a card taken \
         back off a foundation. Turning the waste over costs 100 points in Draw 1 and 20 in \
         Draw 3. The score never drops below 0.",
        "Vegas: each deal costs $52 and each card sent to a foundation pays $5, so 11 cards \
         break even. Draw 1 allows one pass through the stock and Draw 3 three. The money \
         carries over from deal to deal until the scoring is changed.",
        "Undo takes back the points of the move it undoes.",
    ],
    tips: &[
        "Uncover face-down cards early, starting with the longest columns.",
        "Empty a column only when you have a King ready to move into it.",
        "Hold back low cards from the foundations if you still need them to place other cards.",
    ],
};

pub(crate) const CRAZY_EIGHTS: HelpContent = HelpContent {
    goal: "Be the first player to get rid of every card in your hand.",
    setup: &[
        "With 2 players each gets 7 cards; with 3 or 4 players each gets 5.",
        "The rest form the stock, and its top card is turned up to start the discard pile.",
    ],
    how_to_play: &[
        "On your turn, play one card that matches the top discard by suit or by rank.",
        "Eights are wild: play one on any card and name the suit the next player must follow.",
        "If you cannot play, draw from the stock until you can. If the stock is empty, pass.",
        "The first player with no cards left wins the hand.",
        "If the stock is empty and nobody can play, the hand with the fewest points wins it.",
    ],
    controls: &[
        "Choose 2, 3 or 4 players above the table; changing it starts a new game.",
        "On your turn, the cards you can play are raised. Click one to play it.",
        "After clicking an eight, pick the suit to follow from the buttons above the table.",
        "When nothing fits, click the stock or press Draw; with an empty stock, press Pass.",
        "Press Next hand after a hand ends. Scores add up until you start a new game.",
    ],
    scoring: &[
        "The winner scores the cards left in the other hands: 50 per eight, 10 per King, \
         Queen or Jack, 1 per Ace, and face value for the rest.",
    ],
    tips: &[
        "Save your eights for when you are stuck.",
        "When you play an eight, name the suit you hold the most of.",
        "Notice which suits an opponent draws on: they are probably out of that suit.",
    ],
};

pub(crate) const GO_FISH: HelpContent = HelpContent {
    goal: "Collect the most books, where a book is all four cards of one rank.",
    setup: &[
        "With 2 or 3 players each gets 7 cards; with 4 players each gets 5.",
        "The rest are spread face down as the pond.",
    ],
    how_to_play: &[
        "On your turn, ask one opponent for a rank you already hold, such as sevens.",
        "If they have any, they hand you all of them and you ask again.",
        "If not, they say \"Go fish\" and you draw from the pond. Drawing the rank you asked \
         for gives you another turn; otherwise play passes left.",
        "Lay down a book as soon as you hold all four cards of a rank.",
        "If your hand runs out, draw one card from the pond.",
        "The game ends when all 13 books are made.",
    ],
    controls: &[
        "Choose 2, 3 or 4 players above the table; changing it deals a new game.",
        "Click a card in your hand to choose its rank. With one opponent that asks at once; \
         with more, click the computer you want to ask.",
        "The middle of the table tells the story of each turn, newest line first.",
        "Computer players take their turns by themselves, about one ask a second.",
    ],
    scoring: &["The player with the most books wins."],
    tips: &[
        "Remember which ranks other players ask for: they hold at least one.",
        "Ask for ranks you hold several of, so a single answer completes a book.",
    ],
};

pub(crate) const FIVE_CARD_DRAW: HelpContent = HelpContent {
    goal: "Win chips by holding the best five-card hand or by making everyone else fold.",
    setup: &["Each player puts in an ante, then receives five face-down cards."],
    how_to_play: &[
        "First betting round: on your turn, check, bet, call, raise or fold.",
        "Each player still in may discard up to three cards and draw replacements.",
        "Second betting round, played the same way.",
        "Showdown: the best hand among the remaining players wins the pot.",
        POKER_HAND_RANKINGS,
    ],
    controls: &[
        "Choose 2 to 6 players above the table; changing it deals a new game. Everyone \
         starts with 1000 chips and antes 5.",
        POKER_BET_CONTROLS,
        "In the draw, click up to three cards to swap (they rise; click again to keep one), \
         then press Draw, or Stand pat to keep them all.",
        POKER_TABLE_CONTROLS,
    ],
    scoring: &["Play continues hand after hand until one player holds every chip."],
    tips: &[
        "Fold weak hands before the draw: high card alone rarely wins.",
        "Keep a pair and draw three; keep three of a kind and draw two.",
        "How many cards an opponent draws hints at what they hold.",
    ],
};

pub(crate) const TEXAS_HOLDEM: HelpContent = HelpContent {
    goal: "Win chips with the best five-card hand made from your two cards and five shared cards.",
    setup: &[
        "The dealer button moves left each hand. The two players after it post the small and \
         big blinds.",
        "Each player receives two private hole cards.",
    ],
    how_to_play: &[
        "Pre-flop betting starts with the player left of the big blind.",
        "The flop: three shared cards are dealt face up, then a betting round.",
        "The turn: a fourth shared card, then a betting round.",
        "The river: a fifth shared card, then the final betting round.",
        "Showdown: each player makes the best five-card hand from their seven cards.",
        "If everyone else folds, the last player wins the pot without showing cards.",
        "A player who goes all in can win only as much from each opponent as they put in; \
         the rest forms a side pot.",
        POKER_HAND_RANKINGS,
    ],
    controls: &[
        "Choose 2 to 9 players above the table; changing it deals a new game. Everyone \
         starts with 1000 chips, and the blinds are 5 and 10.",
        POKER_BET_CONTROLS,
        "Under your cards, Chance to win estimates how often your hand would win against the \
         players still in, from thousands of simulated deals. It sees only your cards and \
         the board.",
        POKER_TABLE_CONTROLS,
    ],
    scoring: &["The game ends when one player holds every chip."],
    tips: &[
        "Play fewer, stronger starting hands: high pairs and high cards of the same suit.",
        "Acting last in a betting round shows you what others did first.",
        "Compare the price of a call with the size of the pot before chasing a draw.",
    ],
};

pub(crate) const FREECELL: HelpContent = HelpContent {
    goal: "Move all 52 cards onto the four foundations, building each suit up from Ace to King.",
    setup: &[
        "All cards are dealt face up into eight columns: four of 7 cards and four of 6.",
        "Four free cells and four foundations start empty.",
    ],
    how_to_play: &[
        "Move the top card of a column onto a card one rank higher of the opposite color.",
        "Each free cell holds one card of any kind.",
        "Any card may fill an empty column.",
        "A run can move together when there are enough empty free cells and columns to carry \
         it one card at a time.",
        "Move Aces to the foundations, then build each foundation up by suit.",
    ],
    controls: &[
        "Drag a card or a run onto a free cell, a foundation or a column.",
        "Click a card to send it to the best legal spot: a foundation, then a column, then a \
         free cell.",
        "Every deal has a number. Type one next to Deal # and press Play deal to replay it or \
         to try a deal a friend suggests; New game picks a random deal.",
        "The status bar explains when a run is too long for the free space you have.",
        "Once every column is in order, the game finishes itself.",
    ],
    scoring: &["You win when all four foundations reach King. Nearly every deal can be won."],
    tips: &[
        "With one empty free cell you can move 2 cards at once, with two 3 cards, and every \
         empty column doubles that.",
        "Keep free cells empty for as long as possible.",
        "An empty column is worth more than an empty free cell.",
        "Look several moves ahead before filling the last free cell.",
    ],
};

pub(crate) const SPIDER: HelpContent = HelpContent {
    goal: "Clear the table by building eight runs from King down to Ace, each in one suit.",
    setup: &[
        "Two decks (104 cards) are dealt into 10 columns with the top card of each face up.",
        "The remaining 50 cards form the stock. Choose 1, 2 or 4 suits for difficulty.",
    ],
    how_to_play: &[
        "Place a card on any card one rank higher, whatever its suit.",
        "A run of cards moves together only if it is in sequence and all one suit.",
        "A complete King-to-Ace run in one suit is removed from the table.",
        "Any card or valid run may fill an empty column.",
        "Click the stock to deal one card onto every column. Every column must hold at least \
         one card first.",
    ],
    controls: &[
        "Choose 1, 2 or 4 suits above the table; changing it deals a new game.",
        "Drag a card or a one-suit run onto another column.",
        "Click a card to move its run to the best column: one topped by the same suit first.",
        "Click the stock in the top-left corner to deal a new row.",
        "The status bar explains why a move or deal was refused.",
    ],
    scoring: &[
        "You win when all eight runs are removed.",
        "The score starts at 500, drops by 1 for every move or deal and rises by 100 for \
         every run removed.",
    ],
    tips: &[
        "Build in the same suit whenever you have the choice.",
        "Empty columns are your most valuable resource.",
        "Deal from the stock only when no useful move remains.",
    ],
};

pub(crate) const PYRAMID: HelpContent = HelpContent {
    goal: "Clear all 28 cards of the pyramid.",
    setup: &[
        "28 cards are dealt face up in a pyramid of seven rows, each row overlapping the one \
         above.",
        "The other 24 cards form the stock.",
    ],
    how_to_play: &[
        "Remove two cards whose values add up to 13. Aces count 1, Jacks 11 and Queens 12, so \
         a Queen pairs with an Ace and a Jack with a Two.",
        "Kings count 13 and are removed on their own.",
        "Only uncovered cards can be used: a card is uncovered once both cards resting on it \
         are gone. The top card of the waste pile can be used too.",
        "Click the stock to turn its next card onto the waste. When the stock runs out, \
         click it to turn the waste over and go through it again; you get three passes in \
         all.",
    ],
    controls: &[
        "Click a King to remove it.",
        "Click one card, then another that makes 13 with it, to remove the pair. Click the \
         picked card again to put it back.",
        "Click the stock, in the top-left corner, to turn a card; the waste is below it.",
        "The status bar explains why a pick was refused.",
    ],
    scoring: &[
        "You win when the pyramid is cleared; the stock and waste may still hold cards.",
        "The status bar counts the cards cleared, the cards left in the stock and the \
         passes left.",
    ],
    tips: &[
        "Uncover the cards near the top early: the top card is the last to come free.",
        "Before pairing with the waste card, check whether that pyramid card has a partner \
         in the pyramid that is about to come free.",
        "Not every deal can be cleared; a deal that runs out of moves is no shame.",
    ],
};

pub(crate) const THREE_PEAKS: HelpContent = HelpContent {
    goal: "Clear all 28 cards of the three peaks.",
    setup: &[
        "28 cards are dealt in three overlapping peaks of four rows; only the bottom row is \
         face up.",
        "One card starts the waste pile and the other 23 form the stock.",
    ],
    how_to_play: &[
        "Play any face-up card that is one rank above or below the waste card, whatever its \
         suit. It becomes the new waste card.",
        "Kings and Aces count as next to each other, so the ranks wrap around.",
        "A card turns face up once both cards resting on it are gone.",
        "When nothing plays, click the stock to turn its next card onto the waste. The stock \
         is gone through only once.",
    ],
    controls: &[
        "Click a face-up card to play it onto the waste.",
        "Click the stock, left of the waste below the peaks, to turn a card.",
        "The status bar explains why a play was refused.",
    ],
    scoring: &[
        "You win when all three peaks are cleared.",
        "Each play adds the length of the current run: the first card after a turn scores \
         1, the next 2, then 3, and so on. Turning a stock card starts a new run.",
    ],
    tips: &[
        "When two cards play, pick the one that leads to the longer run, or the one that \
         turns over a face-down card.",
        "Clearing a peak's lower cards first opens more choices for later.",
    ],
};

pub(crate) const HEARTS: HelpContent = HelpContent {
    goal: "Have the lowest score when any player reaches 100 points.",
    setup: &[
        "Four players receive 13 cards each.",
        "Before each hand, pass three cards: left, then right, then across, then no pass, \
         repeating.",
    ],
    how_to_play: &[
        "The player holding the 2 of clubs leads it to the first trick.",
        "Follow the suit that was led if you can; otherwise play any card.",
        "The highest card of the led suit wins the trick, and its winner leads next.",
        "Hearts cannot be led until a heart has been played, unless you hold only hearts.",
        "No hearts or queen of spades may be played on the first trick, unless you hold \
         nothing else.",
    ],
    controls: &[
        "To pass, click three cards (they rise), then press the Pass button above the table. \
         Click a raised card again to put it back.",
        "On your turn, the cards you may play are raised. Click one to play it.",
        "The status bar explains why a card is not allowed.",
        "Each panel shows a player's score and, in brackets, the points taken this hand.",
        "The finished trick stays on the table for a moment, captioned with who took it.",
        "Press Next hand when a hand is scored.",
    ],
    scoring: &[
        "Each heart you take scores 1 point, and the queen of spades scores 13.",
        "Shooting the moon: take all 13 hearts and the queen of spades, and every other player \
         scores 26 instead of you.",
    ],
    tips: &[
        "Pass away high spades and high hearts.",
        "Empty your hand of one suit so you can discard penalty cards on those tricks.",
        "If one player is taking every heart, take one yourself to stop them shooting the moon.",
    ],
};

pub(crate) const SPADES: HelpContent = HelpContent {
    goal: "Be the first team to reach 500 points. You and the computer across the table \
           (your partner) play against the computers on your left and right.",
    setup: &[
        "Four players receive 13 cards each. The deal passes to the left after every hand.",
        "Starting left of the dealer, each player bids the number of tricks they expect to \
         take, from 1 to 13, or Nil, a promise to take none.",
        "Partners add their bids together: the team must take at least that many tricks.",
    ],
    how_to_play: &[
        "The player left of the dealer leads any card to the first trick.",
        "Follow the suit that was led if you can; otherwise play any card, a spade included.",
        "Spades are trump: the highest spade wins the trick, or, if no spade was played, the \
         highest card of the led suit. The winner leads next.",
        "Spades cannot be led until a spade has been played, unless you hold only spades.",
    ],
    controls: &[
        "To bid, press Nil or a number above the table when it is your turn.",
        "On your turn, the cards you may play are raised. Click one to play it.",
        "The status bar explains why a card is not allowed.",
        "Each panel shows a player's bid and the tricks taken so far; the bar above the table \
         shows both teams' scores and bags.",
        "Hint frames the bid or card the computer would choose for you.",
        "Press Next hand when a hand is scored.",
    ],
    scoring: &[
        "A team that takes at least its bid scores 10 points per trick bid, plus 1 for each \
         extra trick (a bag). A team that falls short loses 10 points per trick bid.",
        "Every 10 bags a team collects costs it 100 points, so taking far more than the bid \
         is risky.",
        "Nil scores 100 if that player takes no tricks, and loses 100 if they take any. Tricks \
         taken by a Nil bidder count as bags and do not help their partner's bid.",
        "The game ends after a hand in which a team reaches 500, if the scores are not tied. \
         A team that falls to -200 loses.",
    ],
    tips: &[
        "Count Aces, guarded Kings and high spades when you bid; long spades win tricks late \
         in the hand.",
        "When your partner is already winning a trick, play low and save your high cards.",
        "If your partner bid Nil, try to win the tricks they might otherwise take.",
    ],
};

pub(crate) const EUCHRE: HelpContent = HelpContent {
    goal: "Be the first team to reach 10 points. You and the computer across the table \
           (your partner) play against the computers on your left and right.",
    setup: &[
        "The deck has 24 cards: Nine, Ten, Jack, Queen, King and Ace of each suit.",
        "Each player receives five cards, and the next card is turned up. The deal passes \
         to the left after every hand.",
        "Starting left of the dealer, each player may order up the turned card, making its \
         suit trump; the dealer then picks it up and discards a card. Or they pass.",
        "If all four pass, the card is turned down and each player in turn may name another \
         suit as trump. The dealer cannot pass in this second round.",
        "Whoever chooses trump may go alone: their partner sits the hand out, for more \
         points.",
    ],
    how_to_play: &[
        "Trumps rank highest: the Jack of trump (the right bower), then the other Jack of the \
         same color (the left bower, which counts as a trump), then Ace, King, Queen, Ten and \
         Nine.",
        "The player left of the dealer leads the first trick. Follow the suit that was led \
         if you can; otherwise play any card.",
        "The highest trump wins the trick, or, with no trump in it, the highest card of the \
         led suit. The winner leads next.",
    ],
    controls: &[
        "When it is your call, press Order up (Pick up when you dealt) or Pass, or, in the \
         second round, a suit button. Tick Go alone first to play alone.",
        "After picking up as dealer, click a card to discard it.",
        "On your turn, the cards you may play are raised. Click one to play it.",
        "The bar above the table shows both teams' scores and tricks, and who called trump.",
        "Hint frames the call, discard or card the computer would choose for you.",
        "Press Next hand when a hand is scored.",
    ],
    scoring: &[
        "The team that chose trump (the makers) scores 1 point for three or four tricks, and \
         2 for all five.",
        "Alone, taking all five tricks scores 4 points.",
        "If the makers take fewer than three tricks they are euchred, and the other team \
         scores 2 points.",
    ],
    tips: &[
        "Count the bowers: both Jacks of a color are trumps when that color is called.",
        "Order up with three trumps, or two good ones and a side Ace.",
        "When your partner called trump, lead a trump to help draw the opponents' trumps.",
    ],
};

pub(crate) const GIN_RUMMY: HelpContent = HelpContent {
    goal: "Be first to 100 points by forming melds and catching the computer with deadwood.",
    setup: &[
        "Each player gets 10 cards. One card starts the discard pile and the rest form the \
         stock.",
        "The players take turns to go first, hand by hand.",
    ],
    how_to_play: &[
        "On your turn, draw the top card of the stock or take the top card of the discard \
         pile, then discard one card. A card just taken from the pile cannot go straight \
         back.",
        "Melds are sets of three or four cards of one rank and runs of three or more cards \
         in a row in one suit, Ace low (Queen-King-Ace is not a run).",
        "Cards in no meld are deadwood: Aces count 1, number cards their number and Jacks, \
         Queens and Kings 10.",
        "With 10 or less deadwood after your discard you may knock: the hands are shown and \
         the other player lays deadwood off on your melds, extending your runs and sets.",
        "If the stock runs down to two cards with no knock, the hand is drawn.",
    ],
    controls: &[
        "Click the stock to draw, or the discard pile to take its card.",
        "Then click a card in your hand to discard it. Your hand is grouped into melds, and \
         raised cards are deadwood.",
        "To knock, press Knock, then click the card to discard; the cards you can knock with \
         are raised. Press Knock again to change your mind.",
        "Next hand deals again once a hand is over.",
    ],
    scoring: &[
        "A knock scores the difference between the two players' deadwood.",
        "If the other player's deadwood is not higher than the knocker's, that is an \
         undercut: they score the difference plus 25.",
        "Knocking with no deadwood is gin: 25 points plus all the other player's deadwood, \
         and nothing may be laid off.",
        "The first player to reach 100 points wins the game. Stats count each hand.",
    ],
    tips: &[
        "Keep low cards: they cost little if you are caught.",
        "Watch what the computer takes from the pile and avoid discarding cards it can use.",
        "Knocking early with a little deadwood often beats waiting for gin.",
    ],
};

pub(crate) const CRIBBAGE: HelpContent = HelpContent {
    goal: "Be first to 121 points.",
    setup: &[
        "Each player gets six cards and lays two of them away into the crib, a third hand \
         that scores for the dealer. The deal alternates every hand.",
        "A starter card is turned from the deck; a Jack gives the dealer 2 at once.",
    ],
    how_to_play: &[
        "The play: starting with the player who did not deal, take turns laying a card and \
         saying the running count (Aces count 1, pictures 10). The count may not pass 31.",
        "Laying a card scores 2 for a count of 15 or 31, 2 for a pair with the card before, \
         6 for three of a kind and 12 for four, and the length of any run of three or more \
         among the latest cards, in any order.",
        "A player who cannot lay a card says go; the other lays on while they can. The last \
         card before the count starts again from 0 scores 1, unless it made 31.",
        "The show: each hand, then the crib, counts with the starter: 2 for each set of \
         cards making 15, 2 for each pair, the length of each run, 4 for a flush in the \
         hand (5 with the starter; a crib flush needs all five), and 1 for the Jack of the \
         starter's suit. The player who did not deal counts first.",
    ],
    controls: &[
        "Click two cards to pick them, then press Lay away to put them in the crib.",
        "In the play, click a raised card to lay it; go is said for you when no card fits.",
        "The commentary beside the cards explains every point.",
        "Next hand deals again after the show.",
    ],
    scoring: &[
        "The first player to 121 wins at once, even partway through the play or the show.",
        "Stats count each game.",
    ],
    tips: &[
        "Keep fives and cards that add up to 15; lay away cards that cannot help your hand.",
        "Lay pairs and fives into your own crib, not the computer's.",
        "Avoid making the count 5 or 21: a ten-card then scores 2 for your opponent.",
    ],
};

pub(crate) const BLACKJACK: HelpContent = HelpContent {
    goal: "Beat the dealer by finishing closer to 21 without going over.",
    setup: &[
        "Place a bet. You and the dealer each get two cards; one dealer card stays face down.",
    ],
    how_to_play: &[
        "Number cards count their value, face cards count 10, and Aces count 1 or 11.",
        "Hit to take another card, or Stand to keep your total.",
        "Double: double your bet and take exactly one more card.",
        "Split: if your first two cards share a rank, split them into two hands with equal bets.",
        "Going over 21 is a bust, and you lose the bet.",
        "The dealer then reveals their hidden card and draws until reaching 17 or more, and \
         stands on every 17, soft or hard.",
        "If the dealer's first two cards make 21, the round ends at once.",
        "Split Aces receive one card each. Up to four hands can come from splitting.",
    ],
    controls: &[
        "Set your bet (in steps of $10) and press Deal.",
        "Press Hit, Stand, Double or Split; buttons that do not apply are greyed out.",
        "Tick Show hints to mark the basic-strategy move and name it in the status bar.",
        "After splitting, the hand you are playing has a gold outline.",
        "You start with $1000. If you run out, press Reset bank.",
    ],
    scoring: &[
        "A win pays 1 to 1. A blackjack (an Ace and a 10-point card as your first two cards) \
         pays 3 to 2. A tie returns your bet.",
    ],
    tips: &[
        "Stand on 17 or more.",
        "Hit on 12 to 16 when the dealer shows 7 or higher.",
        "Double on 11 unless the dealer shows an Ace, and on 10 unless the dealer shows 10 \
         or an Ace.",
        "Always split Aces and eights; never split fives or tens.",
    ],
};

pub(crate) const WAR: HelpContent = HelpContent {
    goal: "Win all 52 cards.",
    setup: &["The deck is split evenly between two players, face down."],
    how_to_play: &[
        "Both players turn over their top card. The higher rank takes both; Aces are high.",
        "On a tie, each player lays three cards face down and one face up. The higher face-up \
         card takes the whole pile. Repeat if it ties again.",
        "Won cards go to the bottom of your pile.",
        "A player who runs out of cards loses. If you run short during a war, your last card \
         is the one turned face up.",
    ],
    controls: &[
        "Press Play round, or click your pile at the bottom left, to flip the next cards.",
        "Tick Auto-play to let the rounds play themselves, and drag the slider to change the \
         speed.",
        "In a war, the face-down cards fan out under each new face-up card.",
    ],
    scoring: &["The game ends when one player holds all 52 cards."],
    tips: &["War is pure luck: turn on auto-play and watch the battle unfold."],
};

pub(crate) const CHESS: HelpContent = HelpContent {
    goal: "Checkmate the opposing king: attack it so that it has no safe move.",
    setup: &[
        "Each side starts with 8 pawns, 2 rooks, 2 knights, 2 bishops, a queen and a king. \
         White moves first.",
    ],
    how_to_play: &[
        "King: one square in any direction. Queen: any distance in a straight line or diagonal.",
        "Rook: any distance in a straight line. Bishop: any distance diagonally.",
        "Knight: an L shape, two squares one way and one square sideways; it jumps over pieces.",
        "Pawn: one square forward, or two from its starting square; it captures one square \
         diagonally forward.",
        "Capture by moving onto an opposing piece's square.",
        "Castling: move the king two squares toward a rook, and the rook to the square the king \
         crossed. Neither may have moved, the squares between must be empty, and the king may \
         not be in, pass through or land in check.",
        "En passant: a pawn that moves two squares past an opposing pawn may be captured as if \
         it had moved one, on the very next move only.",
        "Promotion: a pawn reaching the far rank becomes a queen, rook, bishop or knight.",
        "You may never leave your own king in check.",
    ],
    controls: &[
        "Click one of your pieces, then click a marked square to move it there. Dots mark \
         empty squares and rings mark captures; the last move is tinted.",
        "To castle, move the king two squares toward the rook. When a pawn reaches the last \
         rank, pick the new piece from the buttons above the board.",
        "You play White. Undo takes back your move and the computer's reply.",
        "The move list shows the game in standard notation; Copy PGN copies it in the format \
         other chess programs open.",
    ],
    scoring: &[
        "Checkmate wins. A player with no legal move who is not in check is stalemated, and the \
         game is a draw.",
        "The game is also drawn by threefold repetition, by 50 moves with no capture or pawn \
         move, or when neither side has enough pieces to checkmate.",
    ],
    tips: &[
        "Control the four center squares.",
        "Develop knights and bishops early, and castle to protect your king.",
        "Before each move, check what your opponent's last move threatens.",
    ],
};

pub(crate) const SHOGI: HelpContent = HelpContent {
    goal: "Checkmate the opposing king.",
    setup: &[
        "The 9x9 board starts with 20 pieces per side: a king, 2 gold generals, 2 silver \
         generals, 2 knights, 2 lances, a rook, a bishop and 9 pawns.",
        "Black (sente) moves first.",
    ],
    how_to_play: &[
        "King: one square in any direction. Gold general: one square in any direction except \
         diagonally backward.",
        "Silver general: one square diagonally, or one square straight forward.",
        "Knight: two squares forward and one sideways, jumping over pieces. It never moves \
         backward or sideways.",
        "Lance: any distance straight forward. Pawn: one square straight forward, and it \
         captures the same way.",
        "Rook: any distance in a straight line. Bishop: any distance diagonally.",
        "Promotion: a piece that moves into, within or out of the farthest three rows may turn \
         over and promote. A promoted rook also moves one square diagonally, a promoted bishop \
         also moves one square straight, and a promoted silver, knight, lance or pawn moves like \
         a gold general. Kings and gold generals never promote.",
        "A pawn or lance reaching the last row, or a knight reaching the last two rows, must \
         promote.",
        "Drops: a captured piece joins your hand. Instead of moving, you may place it unpromoted \
         on any empty square as your own piece.",
        "You may not drop a pawn on a column that already holds one of your unpromoted pawns, \
         drop a pawn to give immediate checkmate, or drop a piece where it could never move.",
    ],
    controls: &[
        "You play Sente, at the bottom. Pieces are tiles pointing at the opponent, written in \
         red once promoted.",
        "Settings chooses what the pieces show: the kanji of a traditional set with a small \
         English name below (the default), the kanji alone, or the letters P, L, N, S, G, B, R \
         and K.",
        "The kanji: pawn 歩, lance 香, knight 桂, silver 銀, gold 金, bishop 角, rook 飛, and the \
         kings 玉 (yours) and 王. Promoted: tokin と, lance 杏, knight 圭, silver 全, horse 馬 and \
         dragon 龍.",
        "Click one of your pieces, then a dotted square to move it. When a move may promote or \
         not, choose with the Promote buttons above the board.",
        "Captured pieces wait in your hand on the right (Gote's on the left). Click one, then \
         an empty dotted square to drop it.",
        "Files are numbered 9 to 1 across the top and ranks a to i down the right, as the move \
         list uses them: P-7f moves a pawn to 7f, S*5e drops a silver, + promotes. Undo takes \
         back your move and the reply.",
    ],
    scoring: &[
        "Checkmate wins. The same position repeated four times is a draw, unless one side was \
         giving check every move, in which case that side loses.",
    ],
    tips: &[
        "Pieces are never gone for good: every capture strengthens the capturer's hand.",
        "Shelter your king behind gold and silver generals early in the game.",
        "A drop close to the opposing king is often the fastest attack.",
    ],
};

pub(crate) const CHECKERS: HelpContent = HelpContent {
    goal: "Capture all opposing pieces or leave your opponent with no legal move.",
    setup: &[
        "Each player has 12 pieces on the dark squares of the three rows nearest them. Dark \
         moves first.",
    ],
    how_to_play: &[
        "Move a piece one square diagonally forward onto an empty dark square.",
        "Capture by jumping diagonally over an opposing piece onto the empty square beyond it.",
        "Captures are mandatory. If a jump lands where another jump is possible, keep jumping.",
        "A piece reaching the far row is crowned a king, which may also move and jump backward.",
    ],
    controls: &[
        "Click one of your pieces, then click a highlighted square to move it there.",
        "Pieces that can move are ringed in blue. When a capture is possible, only capturing \
         pieces are ringed and the status bar says you must capture.",
        "A multi-jump is one move: click the square where the piece finally lands.",
        "Kings carry a gold ring. You play Dark and move first; Undo takes back your move and \
         the reply.",
    ],
    scoring: &[
        "The player who cannot move, or has no pieces, loses.",
        "If 40 moves each pass with no capture and no man moved, the game is a draw.",
    ],
    tips: &[
        "Keep your back row filled to stop opposing pieces becoming kings.",
        "Trade pieces when you are ahead.",
        "Use forced captures to pull opposing pieces into a double jump.",
    ],
};

pub(crate) const REVERSI: HelpContent = HelpContent {
    goal: "Finish with more discs of your color on the board.",
    setup: &["Four discs start in the center: two of each color, placed diagonally. Dark first."],
    how_to_play: &[
        "Place a disc so that one or more straight lines of opposing discs sit between it and \
         another of your discs, horizontally, vertically or diagonally.",
        "Every opposing disc in those lines flips to your color.",
        "A move must flip at least one disc. If you have no such move, you pass.",
        "The game ends when neither player can move.",
    ],
    controls: &[
        "Click a square to place a disc. Small dots mark the squares where you may move.",
        "You play Dark and move first. Pick Easy, Medium or Hard for a computer opponent, or \
         2 players to take turns at one computer.",
        "When a player has no move, the pass happens automatically and the status bar says so.",
        "A red dot marks the last disc placed. Undo takes back your move and the reply.",
    ],
    scoring: &["The player with more discs at the end wins."],
    tips: &[
        "Corners can never be flipped: take them when you can.",
        "Avoid the squares touching an empty corner; they hand the corner to your opponent.",
        "In the middle game, fewer discs often means more choices of move.",
    ],
};

pub(crate) const CONNECT_FOUR: HelpContent = HelpContent {
    goal: "Be first to line up four of your discs in a row.",
    setup: &["The upright board has 7 columns and 6 rows, and starts empty."],
    how_to_play: &[
        "On your turn, drop a disc into any column that is not full. It falls to the lowest \
         empty space.",
        "Four in a row horizontally, vertically or diagonally wins.",
        "If the board fills with no winner, the game is a draw.",
    ],
    controls: &[
        "Click anywhere in a column to drop a disc there. A faint disc above the board shows \
         where it will go.",
        "You play Red and move first. Pick Easy, Medium or Hard for a computer opponent, or \
         2 players to take turns at one computer.",
        "Undo takes back your last disc and the computer's reply.",
    ],
    scoring: &[],
    tips: &[
        "The center column takes part in the most possible lines.",
        "Always block an opponent's open three.",
        "Set up two threats at once so your opponent can block only one.",
    ],
};

pub(crate) const NINE_MENS_MORRIS: HelpContent = HelpContent {
    goal: "Leave your opponent with only two pieces, or with no move to make.",
    setup: &[
        "The board has 24 points on three nested squares, joined by lines at the middle of \
         each side. It starts empty, and each player holds nine pieces.",
    ],
    how_to_play: &[
        "Take turns placing one piece on any empty point until both players have placed all \
         nine.",
        "Then take turns sliding one of your pieces along a line to an empty neighboring \
         point.",
        "Three of your pieces in a row along a line form a mill. Forming one lets you remove \
         an opposing piece that is not in a mill, or any piece if all of them are.",
        "With only three pieces left, your pieces may fly to any empty point.",
        "A player reduced to two pieces, or with no legal move, loses. Fifty moves in a row \
         with no piece removed, once all pieces are placed, draw the game.",
    ],
    controls: &[
        "While placing, click an empty point. Later, click one of your pieces, then a dotted \
         point to move it there.",
        "When a move forms a mill, the pieces you may remove are ringed in red: click one.",
        "You play White and move first. Pick Easy, Medium or Hard for a computer opponent, \
         2 players to take turns at one computer, or LAN to play over the network.",
        "Undo takes back your last move and the computer's reply.",
    ],
    scoring: &[],
    tips: &[
        "The midpoints of the middle square touch four points: they are the strongest \
         places early on.",
        "Do not fill the board in a hurry: a piece that cannot move is no help later.",
        "A running mill, one piece that slides out and back in, removes a piece every second \
         turn.",
        "Block two in a row before your opponent can complete it.",
    ],
};

pub(crate) const GOMOKU: HelpContent = HelpContent {
    goal: "Be first to make an unbroken line of five stones.",
    setup: &["The board is a grid of 15 by 15 lines, and starts empty."],
    how_to_play: &[
        "Take turns placing one stone of your color on any empty crossing. Stones never \
         move and are never removed.",
        "Five or more of your stones in a row, across, down or diagonally, wins.",
        "If the board fills with no winner, the game is a draw.",
    ],
    controls: &[
        "Click a crossing to place a stone there. A red dot marks the latest stone.",
        "You play Black and move first. Pick Easy, Medium or Hard for a computer opponent, \
         2 players to take turns at one computer, or LAN to play over the network.",
        "Undo takes back your last stone and the computer's reply.",
    ],
    scoring: &[],
    tips: &[
        "An open four, with both ends empty, cannot be stopped: the opponent can block only \
         one end.",
        "Block an open three at once, before it becomes an open four.",
        "Look for a move that makes two threats at once, such as two open threes.",
        "Playing near the center keeps the most lines open.",
    ],
};

pub(crate) const HEX: HelpContent = HelpContent {
    goal: "Join your two edges of the board with an unbroken chain of your stones.",
    setup: &[
        "The board is a rhombus of 11 by 11 hexagons, and starts empty. Red owns the top and \
         bottom edges, Blue the left and right.",
    ],
    how_to_play: &[
        "Take turns placing one stone of your color on any empty hexagon. Stones never move \
         and are never removed.",
        "The first player to link their two edges with a chain of touching stones wins.",
        "Hex never ends in a draw: once the board is full, exactly one player has a chain.",
    ],
    controls: &[
        "Click a hexagon to place a stone there. A white dot marks the latest stone.",
        "You play Red and move first. Pick Easy, Medium or Hard for a computer opponent, \
         2 players to take turns at one computer, or LAN to play over the network.",
        "Undo takes back your last stone and the computer's reply.",
    ],
    scoring: &[],
    tips: &[
        "Two stones with two shared empty neighbors form a bridge: if one neighbor is taken, \
         take the other and they stay linked.",
        "The center of the board reaches both of your edges most easily.",
        "Blocking from a distance works better than placing a stone right in front of the \
         opposing chain, which is easy to go around.",
        "Moving first is a big advantage in Hex.",
    ],
};

pub(crate) const DOMINOES: HelpContent = HelpContent {
    goal: "Be first to 100 points by playing out your tiles before the computer does.",
    setup: &[
        "A double-six set has 28 tiles, each showing two numbers from 0 to 6. Each player \
         draws 7; the other 14 stay face down in the boneyard.",
        "You lead the first hand; after that the lead alternates.",
    ],
    how_to_play: &[
        "The leader lays any tile to start the line.",
        "Take turns adding one tile to either end of the line. The touching halves must \
         show the same number.",
        "If no tile matches, draw from the boneyard until one does. With the boneyard empty, \
         pass instead.",
        "The hand ends when a player plays their last tile, or when both players pass in a \
         row and the line is blocked.",
    ],
    controls: &[
        "Your tiles that match stand raised: click one to play it. If it fits both ends, \
         click the end tile of the line to lay it there.",
        "Press Draw or Pass when nothing matches, and Next hand once a hand is over.",
        "Hint frames the tile the computer would play in your place.",
    ],
    scoring: &[
        "Going out scores the pips left in the other player's hand.",
        "A blocked hand scores the heavier hand's pips for the player with fewer pips; equal \
         hands score nothing.",
    ],
    tips: &[
        "Play heavy tiles early: they cost the most if you are caught holding them.",
        "Keep a variety of numbers so you can follow whatever end appears.",
        "When the computer draws or passes, it lacks both numbers showing: try to leave \
         those numbers at the ends.",
    ],
};

pub(crate) const BACKGAMMON: HelpContent = HelpContent {
    goal: "Be first to move all 15 of your checkers home and bear them off the board.",
    setup: &[
        "From your side, you start with 2 checkers on your 24-point, 5 on your 13-point, 3 on \
         your 8-point and 5 on your 6-point. Your opponent mirrors this.",
    ],
    how_to_play: &[
        "Roll two dice and move checkers by each number separately. One checker may use both.",
        "A double is played four times.",
        "You may land on a point that is empty, holds your checkers, or holds a single opposing \
         checker (a blot). Landing on a blot hits it and sends it to the bar.",
        "A point holding two or more opposing checkers is blocked.",
        "Checkers on the bar must re-enter in your opponent's home board before any other move.",
        "Once all 15 of your checkers are in your home board, you may bear them off.",
        "You must use both dice if you can; otherwise use the larger one.",
    ],
    controls: &[
        "You play White, moving counterclockwise toward your home board at the bottom right. \
         The opening roll decides who starts.",
        "Click Roll, then click a checker (or the bar) and click one of the outlined points to \
         move it by one die. Click the tray on the right to bear off.",
        "Checkers you can move are ringed. Undo takes back a step; click Done when your dice \
         are played.",
        "Tick Doubling cube to play with the cube: Double appears before you roll, and Accept \
         and Decline answer a double. The score bar keeps a running total.",
    ],
    scoring: &[
        "A normal win scores 1. A gammon (your opponent bore off no checkers) scores 2. A \
         backgammon (they also have a checker on the bar or in your home board) scores 3.",
        "With the doubling cube, either player may offer to double the stakes before rolling; \
         refusing concedes the game.",
    ],
    tips: &[
        "Build blocked points in your home board to trap hit checkers.",
        "Avoid leaving blots within six points of opposing checkers.",
        "When you are ahead in the race, run your back checkers home.",
    ],
};

pub(crate) const MANCALA: HelpContent = HelpContent {
    goal: "Collect more seeds in your store than your opponent.",
    setup: &[
        "Each player has a row of 6 pits with 4 seeds in each, and a store at their right-hand \
         end.",
    ],
    how_to_play: &[
        "Pick up every seed from one of your pits and sow them one at a time counterclockwise, \
         including your own store but skipping your opponent's.",
        "If the last seed lands in your store, take another turn.",
        "If the last seed lands in an empty pit on your side and the opposite pit holds seeds, \
         capture it and every seed in the opposite pit into your store.",
        "When one player's pits are all empty, the other player stores the seeds left on their \
         side and the game ends.",
    ],
    controls: &[
        "Click one of your pits to sow it. Pits you can sow are outlined in gold.",
        "You play South: the bottom row, with your store on the right. Against a second \
         player, North clicks the top row.",
        "Each hole shows its seed count; a red dot marks where the last seed landed.",
        "The status bar announces captures and extra turns. Undo takes back your move and the \
         computer's reply.",
    ],
    scoring: &["The player with more seeds in their store wins."],
    tips: &[
        "Look for moves that end in your store for a free turn.",
        "Watch for empty pits on your opponent's side that face full pits on yours.",
    ],
};

pub(crate) const TIC_TAC_TOE: HelpContent = HelpContent {
    goal: "Be first to get three of your marks in a row.",
    setup: &["The 3x3 grid starts empty. X moves first."],
    how_to_play: &[
        "Players take turns placing their mark in an empty square.",
        "Three in a row horizontally, vertically or diagonally wins.",
        "If all nine squares fill with no winner, the game is a draw.",
    ],
    controls: &[
        "Click an empty square to place your mark. You are X and move first.",
        "Choose Easy, Medium or Hard to play the computer, or 2 players to share the mouse.",
        "Undo takes back your last move and the computer's reply.",
    ],
    scoring: &[],
    tips: &[
        "Start in the center or a corner.",
        "Block any line where your opponent has two marks.",
        "Create a fork: two lines that each need one more mark.",
        "With perfect play from both sides, every game is a draw.",
    ],
};

pub(crate) const DOTS_AND_BOXES: HelpContent = HelpContent {
    goal: "Claim more boxes than your opponent.",
    setup: &["The game starts with a grid of dots and no lines."],
    how_to_play: &[
        "On your turn, draw one horizontal or vertical line between two neighboring dots.",
        "Drawing the fourth side of a box claims it, and you must draw another line.",
        "The game ends when every box is claimed.",
    ],
    controls: &[
        "Click between two neighboring dots to draw the line joining them; the line under the \
         pointer is previewed in your color.",
        "Choose a board of 3x3 to 8x8 boxes above the board. You play Blue and move first.",
        "The most recent line is drawn in gold. Undo takes back your line and the computer's \
         reply.",
    ],
    scoring: &["The player with more boxes wins."],
    tips: &[
        "Avoid drawing the third side of a box: your opponent takes it.",
        "Late in the game, count the chains of boxes before you move.",
        "Giving away a short chain can keep control of the longer ones.",
    ],
};

pub(crate) const MINESWEEPER: HelpContent = HelpContent {
    goal: "Reveal every square that does not hide a mine.",
    setup: &[
        "Beginner is 9x9 with 10 mines, Intermediate 16x16 with 40, and Expert 30x16 with 99.",
        "Custom boards run from 5x5 to 50x50 with any mine count that leaves 9 squares free.",
        "Your first reveal is never a mine.",
    ],
    how_to_play: &[
        "Reveal a square. If it hides a mine, the game is lost.",
        "A number shows how many of the 8 surrounding squares hide mines. A blank square opens \
         its neighbors automatically.",
        "Flag squares you know hide mines.",
        "Chording: on a number whose surrounding flags match it, reveal all its other neighbors \
         at once.",
    ],
    controls: &[
        "Left-click a square to reveal it.",
        "Right-click a square to place or remove a flag.",
        "Left-click a revealed number to chord.",
        "Pick Beginner, Intermediate or Expert above the board to start a new game at that size.",
        "Pick Custom to set the width, height and mines, then click Start.",
    ],
    scoring: &["Clear the board in the fastest time for each difficulty."],
    tips: &[
        "A 1 touching exactly one hidden square means that square is a mine.",
        "Along an edge, the pattern 1-2-1 has mines under both 1s.",
        "When no square is certain, reveal one far from known numbers.",
    ],
};

pub(crate) const SUDOKU: HelpContent = HelpContent {
    goal: "Fill the grid so every row, column and 3x3 box contains the digits 1 to 9 once each.",
    setup: &[
        "The 9x9 grid starts with some digits given. Every puzzle has exactly one solution.",
        "Easy gives about 40 digits, Medium 32, Hard 27 and Expert as few as possible.",
    ],
    how_to_play: &[
        "Choose an empty square and enter a digit.",
        "A digit may not repeat in its row, its column or its 3x3 box.",
        "Use pencil marks to note the digits still possible in a square.",
    ],
    controls: &[
        "Click a square to select it, or move the selection with the arrow keys.",
        "Type 1 to 9, or click the digit buttons, to enter a digit. Delete, Backspace or 0 \
         erases.",
        "Turn on Pencil marks (or press P) to enter notes instead. Hold Shift while typing to \
         switch for one digit.",
        "Digits that repeat in a row, column or box turn red.",
        "Hint fills the selected square with its answer, or the next empty or wrong square \
         if the selection is already right.",
        "Pick Easy, Medium, Hard or Expert above the board for a new puzzle at that level.",
    ],
    scoring: &["The puzzle is solved when every square is filled correctly."],
    tips: &[
        "Look for a square where only one digit fits.",
        "Look for a digit that fits in only one square of a row, column or box.",
        "Two squares in a unit that share the same two candidates rule those digits out of the \
         rest of the unit.",
    ],
};

pub(crate) const KILLER_SUDOKU: HelpContent = HelpContent {
    goal: "Fill the grid so every row, column and 3x3 box holds 1 to 9 once, and every cage \
           adds up to its sum.",
    setup: &[
        "Dashed outlines split the 9x9 grid into cages of 1 to 4 squares, each with its sum \
         in the corner.",
        "Few squares, often none, start filled in: the sums are the clues.",
    ],
    how_to_play: &[
        "No digit may repeat in a row, a column or a 3x3 box.",
        "The digits in a cage must add up to the cage's sum.",
        "No digit may repeat inside a cage.",
    ],
    controls: &[
        "Click a square to select it, or move the selection with the arrow keys.",
        "Type a digit, or click the digit buttons, to enter it. Delete, Backspace or 0 erases.",
        "Turn on Pencil marks (or press P) to enter notes instead. Hold Shift while typing to \
         switch for one digit.",
        "A digit repeated in its row, column or box turns red, and so does the sum of a full \
         cage that repeats a digit or misses its sum.",
        "Hint fills the selected square with its answer, or the next empty or wrong square.",
    ],
    scoring: &["The puzzle is solved when every square is filled correctly."],
    tips: &[
        "Some sums allow only one set of digits: 3 in two squares is 1 and 2; 17 is 8 and 9; \
         6 in three squares is 1, 2 and 3.",
        "Every row, column and box adds up to 45. Add the cages that fit inside a box and \
         subtract from 45 to find the squares left over.",
        "A one-square cage's sum is its digit.",
    ],
};

pub(crate) const KAKURO: HelpContent = HelpContent {
    goal: "Fill every white square with a digit from 1 to 9 so each run adds up to its clue.",
    setup: &[
        "Dark squares split the grid into runs: unbroken lines of white squares across or \
         down. A dark square shows the sum of the run to its right above its diagonal, and of \
         the run below it underneath.",
        "Grids come in 5x5, 7x7 and 8x8. A few squares may start filled in.",
    ],
    how_to_play: &[
        "The digits in a run must add up to its clue.",
        "No digit may repeat within a run.",
        "Every white square belongs to one across run and one down run.",
    ],
    controls: &[
        "Click a white square to select it, or move the selection with the arrow keys.",
        "Type a digit, or click the digit buttons, to enter it. Delete, Backspace or 0 erases.",
        "Turn on Pencil marks (or press P) to enter notes instead. Hold Shift while typing to \
         switch for one digit.",
        "A digit repeated in its run turns red, and so does the clue of a full run that \
         repeats a digit or misses its sum.",
        "Hint fills the selected square with its answer, or the next empty or wrong square.",
        "Pick a size above the board for a new puzzle of that size.",
    ],
    scoring: &["The puzzle is solved when every white square is filled correctly."],
    tips: &[
        "Some clues can be made only one way: 3 in two squares is 1 and 2, 4 is 1 and 3, 16 is \
         7 and 9, 17 is 8 and 9; 6 in three squares is 1, 2 and 3, and 24 is 7, 8 and 9.",
        "Where an across run and a down run cross, the square must hold a digit both allow.",
        "Work from the shortest runs and the most extreme sums first.",
    ],
};

pub(crate) const SLITHERLINK: HelpContent = HelpContent {
    goal: "Draw a single closed loop along the dotted lines so every number is surrounded by \
           that many loop edges.",
    setup: &[
        "The grid comes in 5x5, 7x7 or 10x10 cells. Some cells show a number from 0 to 3; \
         the rest are blank.",
    ],
    how_to_play: &[
        "Draw lines between neighboring dots to build the loop.",
        "A number tells how many of its cell's four sides are on the loop. Blank cells may \
         have any number.",
        "The loop must be one unbroken path that never crosses or touches itself and has no \
         loose ends.",
    ],
    controls: &[
        "Click an edge to draw a line; click again to cross it out, and again to clear it.",
        "Right-click an edge, or press F on it, to cross it out directly.",
        "Arrow keys move between edges; Enter or Space presses the highlighted one.",
        "A number turns red when it has too many lines, or when all four sides are decided and \
         it has too few.",
        "Hint draws one missing line, or crosses out a wrong one.",
    ],
    scoring: &["The puzzle is solved when the lines drawn are exactly the loop."],
    tips: &[
        "A 0 rules out all four of its sides: cross them out first.",
        "Every dot has either no lines or exactly two.",
        "A 3 next to a 0 must use the three sides away from the 0.",
        "Two 3s side by side share a line between them, plus their two far sides.",
    ],
};

pub(crate) const MATH_SUDOKU: HelpContent = HelpContent {
    goal: "Fill the grid so each row and column holds every digit once and every cage hits its \
           target.",
    setup: &[
        "Grids run from 4x4 to 9x9. An NxN grid uses the digits 1 to N.",
        "Heavy outlines split the grid into cages, each labeled with a target and an operator.",
    ],
    how_to_play: &[
        "No digit may repeat in a row or a column.",
        "The digits in a cage must combine to its target using its operator.",
        "Plus (+) adds every digit and times (x) multiplies them.",
        "Minus (-) and divide (/) cages have two squares: the larger digit minus, or divided by, \
         the smaller.",
        "A single-square cage shows its answer directly.",
        "Digits may repeat inside a cage, as long as they are not in the same row or column.",
    ],
    controls: &[
        "Click a square to select it, or move the selection with the arrow keys.",
        "Type a digit, or click the digit buttons, to enter it. Delete, Backspace or 0 erases.",
        "Turn on Pencil marks (or press P) to enter notes instead. Hold Shift while typing to \
         switch for one digit.",
        "A digit repeated in its row or column turns red, and so does the label of a full cage \
         that misses its target.",
        "Hint fills the selected square with its answer, or the next empty or wrong square.",
        "Pick a size from 4x4 to 9x9 above the board for a new puzzle of that size.",
    ],
    scoring: &["The puzzle is solved when every square is filled correctly."],
    tips: &[
        "Fill single-square cages first.",
        "Factor large products to find which digits are possible.",
        "Each row and column adds up to 1 + 2 + ... + N.",
    ],
};

pub(crate) const MEMORY_MATCH: HelpContent = HelpContent {
    goal: "Find every matching pair of cards.",
    setup: &["Pairs of picture cards are shuffled and laid face down in a grid."],
    how_to_play: &[
        "Turn over two cards.",
        "If they match, they stay face up. In a two-player game you score the pair and go again.",
        "If they differ, they turn back face down. In a two-player game the turn passes.",
    ],
    controls: &[
        "Click a card to turn it over.",
        "A pair that does not match turns back after a second, or as soon as you click again.",
        "Pick 4x4, 6x6 or 8x8, and 1 player or 2 players, above the board to deal again.",
        "In a two-player game, found pairs are outlined in the finder's color.",
    ],
    scoring: &[
        "Solo: clear the board in the fewest turns and the fastest time.",
        "Two players: whoever finds more pairs wins.",
    ],
    tips: &[
        "Turn an unknown card first, then use what you remember for the second.",
        "Work across the grid in order so positions are easier to recall.",
    ],
};

pub(crate) const CHESS_PUZZLES: HelpContent = HelpContent {
    goal: "Find the one move that forces checkmate on your next move, whatever the other \
           side does: mate in two.",
    setup: &[
        "Each puzzle is a position from a game between computer players. The side that \
         mates is at the bottom of the board.",
        "The puzzles are numbered; Previous and Next move through them, and New game opens \
         the next one.",
    ],
    how_to_play: &[
        "Play the first move. Only one move forces mate: a move that merely threatens mate, \
         or mates against some replies only, is not the solution.",
        "The computer answers with its toughest defense.",
        "Then play a checkmate. Any mating move counts.",
    ],
    controls: &[
        "Click a piece, then a highlighted square. A pawn reaching the last rank asks for \
         the new piece.",
        "A wrong move is taken back and explained in the status bar; try again.",
        "Hint frames the next move of the solution. Show solution plays it out and gives up \
         the puzzle.",
        "The keyboard arrows move a highlight over the board, and Enter or Space clicks.",
    ],
    scoring: &[
        "A solved puzzle counts as a win in the stats, and a shown solution as a loss.",
        "Wrong tries and hints do not count against you, but the status bar notes hints.",
    ],
    tips: &[
        "Look at every check and capture first, then at quiet moves that take squares from \
         the king.",
        "Ask what the defender would do against each idea: the solution leaves no escape.",
    ],
};

/// What both lesson courses share: how the steps, buttons and stats work.
const LESSON_CONTROLS: &[&str] = &[
    "Click a piece and then a square (chess and shogi), or click a point (Go), to make \
     your move. In shogi, click a piece in your hand and then an empty square to drop it.",
    "A move that does not do what the lesson asks is taken back; the status bar repeats \
     the task.",
    "Hint frames a right move. Show solution plays one for you.",
    "Previous and Next move through the lessons, and New game starts again from the first.",
];

pub(crate) const CHESS_LESSONS: HelpContent = HelpContent {
    goal: "Learn the rules of chess by playing them, one short lesson at a time.",
    setup: &[
        "Fourteen lessons, each a position with one rule to try: how every piece moves, \
         pawn captures, promotion, castling, en passant, check and checkmate.",
        "You play White. The text above the board explains the rule; the status bar says \
         what to do.",
    ],
    how_to_play: &[
        "Read the lesson, then make a move that does what it asks.",
        "When the move is right, the board shows it and the status bar says why it works. \
         Press Next for the following lesson.",
    ],
    controls: LESSON_CONTROLS,
    scoring: &["Finishing the last lesson counts as a win in the stats."],
    tips: &[
        "When you are ready, play a real game of Chess against the computer on its easiest \
         level.",
        "Chess Puzzles are a good next step once checkmate feels familiar.",
    ],
};

pub(crate) const GO_LESSONS: HelpContent = HelpContent {
    goal: "Learn the rules of Go by playing them, one short lesson at a time.",
    setup: &[
        "Ten lessons, each a position with one idea to try: liberties and capture, atari, \
         the edge, the suicide and ko rules, two eyes and territory.",
        "You play Black. The text above the board explains the rule; the status bar says \
         what to do.",
    ],
    how_to_play: &[
        "Read the lesson, then place a stone that does what it asks.",
        "When the move is right, the board shows it and the status bar says why it works. \
         Press Next for the following lesson.",
    ],
    controls: LESSON_CONTROLS,
    scoring: &["Finishing the last lesson counts as a win in the stats."],
    tips: &[
        "When you are ready, play a real game of Go against the computer on its easiest \
         level.",
        "Go Problems are a good next step once two eyes make sense.",
    ],
};

pub(crate) const SHOGI_LESSONS: HelpContent = HelpContent {
    goal: "Learn the rules of shogi by playing them, one short lesson at a time.",
    setup: &[
        "Thirteen lessons, each a position with one rule to try: how every piece moves, \
         promotion, the dragon and horse, capturing and dropping pieces, the pawn drop \
         rules, check and checkmate.",
        "You play Sente, at the bottom. The text above the board explains the rule; the \
         status bar says what to do.",
    ],
    how_to_play: &[
        "Read the lesson, then make a move that does what it asks.",
        "When a piece can promote, buttons above the board ask whether to promote it.",
        "When the move is right, the board shows it and the status bar says why it works. \
         Press Next for the following lesson.",
    ],
    controls: LESSON_CONTROLS,
    scoring: &["Finishing the last lesson counts as a win in the stats."],
    tips: &[
        "The pieces are written as set in Settings: kanji with English names, kanji alone \
         or English letters.",
        "When you are ready, play a real game of Shogi against the computer on its easiest \
         level.",
    ],
};

pub(crate) const GO_PROBLEMS: HelpContent = HelpContent {
    goal: "Play Black to kill the White group, or to make the Black group live, as the \
           status bar says.",
    setup: &[
        "Each problem is a corner of a 9 x 9 Go board. Moves are played inside the shaded \
         area; the stones around it are settled.",
        "The problems teach the basic eye shapes: three in a row, the bent three, the \
         pyramid four and the bulky five.",
    ],
    how_to_play: &[
        "A group lives with two separate eyes: empty points it surrounds that the opponent \
         can never fill. A group with one eye can be captured.",
        "To kill, play on the vital point that stops two eyes forming, then keep going until \
         the White group is captured.",
        "To live, play the point that splits the space into two eyes.",
        "After each correct move, White answers with its toughest defense, sometimes a pass.",
    ],
    controls: &[
        "Click a point in the shaded area to place a Black stone.",
        "A wrong move is taken back and explained in the status bar; try again.",
        "Hint frames the next correct move. Show solution plays it out and gives up.",
        "Previous and Next move through the problems, and New game opens the next one.",
    ],
    scoring: &["A solved problem counts as a win in the stats, and a shown solution as a loss."],
    tips: &[
        "Look for the point that touches the most empty points of the eye space: it is \
         usually the vital point for both sides.",
    ],
};

pub(crate) const CODE_BREAKER: HelpContent = HelpContent {
    goal: "Work out the hidden code of four colored pegs in 10 guesses or fewer.",
    setup: &["The code uses 4 pegs chosen from 6 colors. A color may appear more than once."],
    how_to_play: &[
        "Place four pegs as your guess and submit it.",
        "A black feedback peg means one of your pegs is the right color in the right place.",
        "A white feedback peg means one of your pegs is the right color in the wrong place.",
        "Feedback pegs are not in any particular order.",
    ],
    controls: &[
        "Click a color button, or press 1 to 6, to place the next peg of your guess.",
        "Backspace (or Undo) removes the last peg.",
        "Click Submit, or press Enter, once all four pegs are placed.",
        "Each peg shows its color's first letter, so colors never need to be told apart by \
         hue alone.",
    ],
    scoring: &["You win by guessing the exact code; fewer guesses is better."],
    tips: &[
        "Start with two pairs of colors, such as red red blue blue.",
        "Before each guess, rule out every code that conflicts with earlier feedback.",
    ],
};

pub(crate) const NONOGRAMS: HelpContent = HelpContent {
    goal: "Fill in squares to match every row and column clue and reveal a hidden picture.",
    setup: &[
        "Each row and column has a list of numbers, its clue. The grid starts empty.",
        "Every puzzle can be solved one line at a time, without guessing.",
    ],
    how_to_play: &[
        "A clue lists the lengths of the filled runs in that line, in order.",
        "Runs are separated by at least one empty square.",
        "Fill squares you know are part of a run, and mark squares you know are empty.",
        "The puzzle is solved when every line matches its clue.",
    ],
    controls: &[
        "Left-click a square to fill it; right-click to mark it empty. Click again to clear.",
        "Hold the button and drag to fill or mark a whole run at once. Undo takes back the \
         whole drag.",
        "Switch to Mark empty to make the left button mark squares instead.",
        "A clue turns faint once its line matches.",
        "Pick a picture, or a random puzzle from 5x5 to 20x20, from the Puzzle list.",
    ],
    scoring: &[],
    tips: &[
        "A run longer than half its line always covers the middle squares.",
        "Start with the largest clues and with lines whose clue is 0.",
        "Marked empty squares narrow down where the remaining runs fit.",
    ],
};

pub(crate) const LIGHTS_OUT: HelpContent = HelpContent {
    goal: "Turn every light off.",
    setup: &["A 5x5 grid starts with a pattern of lights switched on."],
    how_to_play: &[
        "Pressing a light toggles it and the lights directly above, below, left and right of it.",
        "The puzzle is solved when every light is off.",
    ],
    controls: &[
        "Click a light to press it.",
        "Undo takes back your last press; New game deals a fresh puzzle.",
    ],
    scoring: &["Solve it in as few presses as possible."],
    tips: &[
        "Pressing a light twice undoes it, and the order of presses does not matter.",
        "Chase the lights down: for each row from the top, press the square below every lit \
         light. The lights left in the bottom row tell you which top-row squares to press \
         before chasing again.",
    ],
};

pub(crate) const NUMBER_MERGE: HelpContent = HelpContent {
    goal: "Join matching tiles until one of them reaches 2048.",
    setup: &["The board starts with two tiles, each a 2 or a 4, on an empty 4x4 grid."],
    how_to_play: &[
        "Each move slides every tile as far as it goes in one direction.",
        "Two tiles with the same number that meet join into one tile worth their sum. A tile \
         made this move does not join again in the same move.",
        "After every move a new 2 (sometimes a 4) appears on an empty square.",
        "You win when a 2048 tile appears; you may keep playing for a higher score. The game \
         ends when the board is full and no two neighbors match.",
    ],
    controls: &[
        "Arrow keys or W, A, S, D slide the tiles; so does dragging across the board.",
        "Hint marks the direction a short look-ahead rates best.",
        "Undo takes back your last move; pick 4x4, 5x5 or 6x6 above the board for a new game \
         of that size.",
    ],
    scoring: &[
        "Every join adds the new tile's value to your score.",
        "Your best score is kept when you start a new game.",
    ],
    tips: &[
        "Keep your largest tile in one corner and build a row of falling values away from it.",
        "Favor two directions, such as left and down, and use a third only when stuck.",
        "Empty squares are your breathing room: joining tiles early keeps the board open.",
    ],
};

pub(crate) const FIFTEEN_PUZZLE: HelpContent = HelpContent {
    goal: "Slide the numbered tiles into order, left to right and top to bottom.",
    setup: &["The tiles start shuffled with one empty space. Every shuffle can be solved."],
    how_to_play: &[
        "Slide a tile next to the empty space into it.",
        "The puzzle is solved when the tiles read in order and the space is in the bottom-right \
         corner.",
    ],
    controls: &[
        "Click a tile next to the empty space to slide it.",
        "Or use the arrow keys: each one slides a tile into the space in that direction.",
        "Pick 3x3, 4x4 or 5x5 above the board for a new puzzle of that size.",
    ],
    scoring: &["Solve it in as few moves as possible."],
    tips: &[
        "Solve the top row, then the next row, and leave the last two rows for last.",
        "Finish the last two rows one column at a time, from left to right.",
        "A corner tile needs a small loop of moves to place without disturbing solved tiles.",
    ],
};

pub(crate) const TOWER_OF_HANOI: HelpContent = HelpContent {
    goal: "Move the whole tower of disks from the left peg to the right peg.",
    setup: &["All disks start on the left peg, largest at the bottom."],
    how_to_play: &[
        "Move one disk at a time, always the top disk of a peg.",
        "Never place a disk on top of a smaller disk.",
    ],
    controls: &[
        "Click a peg to pick up its top disk, then click another peg to drop it there.",
        "Click the same peg again to put the disk back.",
        "Pick 3 to 8 disks above the pegs to start over with that many.",
    ],
    scoring: &["The fewest possible moves for n disks is 2^n - 1, such as 7 moves for 3 disks."],
    tips: &[
        "Move the smallest disk on every other turn, always around the pegs in the same \
         direction.",
        "With an odd number of disks, move the smallest disk toward the target peg first.",
    ],
};

pub(crate) const HANGMAN: HelpContent = HelpContent {
    goal: "Guess the hidden word before the drawing is complete.",
    setup: &[
        "The word is shown as blanks, with its category as a hint.",
        "In a two-player game, one player types the secret word and the other guesses.",
    ],
    how_to_play: &[
        "Guess one letter at a time.",
        "A correct letter appears in every blank where it belongs.",
        "A wrong letter adds a part to the drawing. Six wrong guesses lose.",
        "Reveal every letter to win.",
    ],
    controls: &[
        "Click a letter on the on-screen keyboard, or type it on your own keyboard.",
        "Guessed keys turn blue when the letter is in the word and orange when it is not.",
        "Choose Computer picks the word or Two players above the board. With the computer, \
         pick a category or leave it on Any category.",
        "In a two-player game, Player 1 types the secret word (it stays hidden) and presses \
         Start, then Player 2 guesses.",
        "After a loss the missing letters are shown in red. Press New game for another word.",
    ],
    scoring: &[],
    tips: &[
        "Start with vowels and common consonants such as E, T, A, O, N, R and S.",
        "Use the category and the word length to narrow down the possibilities.",
    ],
};

pub(crate) const SEA_BATTLE: HelpContent = HelpContent {
    goal: "Sink all five of the computer's ships before it sinks yours.",
    setup: &[
        "Each side has a 10 x 10 sea with five ships placed at random: a Carrier (5 \
         squares), a Battleship (4), a Cruiser (3), a Submarine (3) and a Destroyer (2).",
        "Ships lie across or down, never diagonally, and do not overlap.",
        "You see your own fleet on the left; the enemy fleet on the right stays hidden.",
    ],
    how_to_play: &[
        "On your turn, fire at one square of the enemy sea.",
        "A hit is marked with a cross, a miss with a small dot.",
        "When every square of a ship is hit, it sinks and is outlined.",
        "Then the computer fires at your sea. Turns alternate, one shot each.",
        "Sink the whole enemy fleet first to win.",
    ],
    controls: &[
        "Click a square of the enemy sea to fire, or move there with the arrow keys and \
         press Enter.",
        "The list under each sea shows which ships are still afloat.",
    ],
    scoring: &[],
    tips: &[
        "Every ship covers at least two squares, so firing at every other square, like the \
         dark squares of a chessboard, finds them all with fewer shots.",
        "After a hit, try the squares beside it; after two hits in a line, keep going along \
         that line.",
    ],
};

pub(crate) const GO: HelpContent = HelpContent {
    goal: "Surround more of the board than your opponent: your stones plus the empty points \
           that only your stones touch.",
    setup: &["The board is a 9 x 9 grid of lines and starts empty. Black moves first."],
    how_to_play: &[
        "On your turn place one stone on any empty point where the lines cross, or pass.",
        "Stones joined along the lines (not diagonally) form a group. The empty points \
         beside a group are its liberties.",
        "A group whose last liberty is filled by the opponent is captured and removed.",
        "You may not play a stone that would have no liberty, unless it captures.",
        "Ko: you may not take back a single stone at once if that would repeat the board; \
         play elsewhere first.",
        "The game ends when both players pass in a row.",
    ],
    controls: &[
        "Click a point to place a stone, or move there with the arrow keys and press Enter.",
        "Press Pass when you think nothing useful is left to play.",
        "You play Black. Pick Easy, Medium or Hard for a computer opponent, or 2 players to \
         take turns at one computer.",
        "A red dot marks the last stone placed. Undo takes back your move and the reply.",
    ],
    scoring: &[
        "Area scoring: each player counts their stones on the board plus the empty regions \
         surrounded only by their stones.",
        "White adds 7.5 points (komi) for moving second; the half point rules out a tie.",
        "Remove stones you agree are dead by capturing them before passing: the count takes \
         the board exactly as it is.",
    ],
    tips: &[
        "Corners are easiest to claim, then the edges, then the center.",
        "A group with two separate eyes (enclosed empty points) can never be captured.",
        "When a group of yours has only one liberty (atari), add a liberty or it will be \
         taken.",
    ],
};

pub(crate) const TILE_PAIRS: HelpContent = HelpContent {
    goal: "Clear the table by removing every tile in matching pairs.",
    setup: &[
        "84 tiles are stacked in four layers. There are 21 different faces: three suits (blue \
         circles, orange squares and green diamonds) with 1 to 7 pips, four tiles of each.",
        "Every deal can be cleared.",
    ],
    how_to_play: &[
        "Pick two free tiles with the same face to remove them.",
        "A tile is free when no tile lies on top of it and its left or right side is open. \
         Tiles that are not free are drawn darker.",
        "The tiles above and beside a tile must go before it can be taken.",
        "If no free pair matches, shuffle: the tiles left are rearranged so that they can \
         still be cleared whenever the layout allows.",
    ],
    controls: &[
        "Click a free tile to select it, then click its match. Click it again to let it go.",
        "Or move between free tiles with the arrow keys and press Enter.",
        "Hint outlines a matching pair. Shuffle rearranges the tiles left. Undo puts the last \
         pair back.",
    ],
    scoring: &["Clearing the table wins. Fewer shuffles is better."],
    tips: &[
        "Take tiles from the top layers and the long rows first: they free the most tiles.",
        "When three or four tiles of a face are free, think about which pair to take: the \
         wrong one can leave a tile buried under its own match.",
    ],
};

pub(crate) const FIVE_DICE: HelpContent = HelpContent {
    goal: "Score more points than the computer by filling all thirteen rows of your \
           scorecard with the best dice combinations you can roll.",
    setup: &["You and the computer each have a scorecard. You take the first turn."],
    how_to_play: &[
        "On your turn roll the five dice up to three times.",
        "Between rolls, keep any dice you like; only the others are rolled again.",
        "After any roll, score the dice in one open row of your scorecard. That ends your \
         turn.",
        "Every row is used exactly once, even if it scores 0, so sometimes you must take a \
         zero in a row you were saving.",
        "After thirteen turns each, the higher total wins.",
    ],
    controls: &[
        "Press Roll to roll the dice that are not kept.",
        "Click a die (or move to it with the arrow keys and press Enter) to keep it or let \
         it go. Kept dice are marked Kept.",
        "Your open rows show what the dice would score there; click one to score it.",
    ],
    scoring: &[
        "Ones to Sixes: the total of the dice showing that number.",
        "Bonus: 35 points when Ones to Sixes add up to 63 or more (three of each number).",
        "Three of a kind and Four of a kind: the total of all five dice, if at least that \
         many dice match.",
        "Full house (three of one number and two of another): 25.",
        "Small straight (four numbers in a row): 30. Large straight (five in a row): 40.",
        "Five of a kind: 50.",
        "Chance: the total of all five dice, whatever they show.",
    ],
    tips: &[
        "Aim for three or more of each number in Ones to Sixes to earn the bonus.",
        "Chance is a safety net for a poor roll late in the game.",
        "When a turn goes badly, take the zero in a row you are unlikely to fill, such as \
         Ones or Five of a kind.",
    ],
};

pub(crate) const WORD_GUESS: HelpContent = HelpContent {
    goal: "Find the hidden five-letter word in six guesses or fewer.",
    setup: &["The computer picks a common English word of five letters."],
    how_to_play: &[
        "Type any five letters and press Enter to guess.",
        "Each letter of the guess is then marked:",
        "Blue (with a bar underneath): the letter is in the word, in exactly that spot.",
        "Orange (with a dot underneath): the letter is in the word, but in another spot.",
        "Grey: the letter is not in the word, or not as many times as you guessed it.",
        "Find the word within six guesses to win.",
    ],
    controls: &[
        "Type on your keyboard or click the on-screen keys. Backspace removes a letter and \
         Enter submits the guess; the on-screen keyboard has Back and Enter keys too.",
        "The on-screen keys take the colour of the best mark each letter has earned.",
        "After a loss the word is shown. Press New game for another word.",
    ],
    scoring: &[],
    tips: &[
        "Start with a word that uses common letters, such as E, A, R, T, O and S.",
        "Guesses need not be real words, so five letters chosen to test new letters can \
         narrow things down quickly.",
        "A letter can appear more than once: an orange mark counts one copy at a time.",
    ],
};

pub(crate) const ANAGRAM: HelpContent = HelpContent {
    goal: "Find the word that uses all seven letters, and as many shorter words as you can.",
    setup: &[
        "Seven scrambled letters spell at least one seven-letter word and many shorter ones.",
        "The words to find are listed by length as blanks.",
    ],
    how_to_play: &[
        "Spell a word of three or more letters from the tiles; each tile is used at most \
         once per word.",
        "A listed word fills in its blanks. A rarer real word that is not listed still scores \
         as a bonus word.",
        "You win as soon as you find a seven-letter word; keep going to fill the list.",
        "Give up shows every word and ends the puzzle.",
    ],
    controls: &[
        "Type letters, or click the tiles; Backspace or Back removes the last letter.",
        "Enter checks the word; Clear empties it; Shuffle mixes the tiles.",
        "Hint shows one more letter of the shortest word you have not found.",
    ],
    scoring: &[
        "A three-letter word scores 1 point, and each extra letter one more.",
        "A seven-letter word scores 5 and a 5-point bonus.",
    ],
    tips: &[
        "Shuffle often: a new order brings new words to mind.",
        "Look for endings such as -S, -ED, -ER and -ING, and try adding them to words you found.",
        "Swap two letters of a word you found to see if it makes another.",
    ],
};

pub(crate) const LETTER_GRID: HelpContent = HelpContent {
    goal: "Find enough words in the grid to reach the points goal before the clock runs out.",
    setup: &[
        "A 4x4 or 5x5 grid of letter tiles and a three-minute clock. The Q tile is always Qu.",
        "The goal is a share of the points every listed word is worth, from 10 to 40.",
    ],
    how_to_play: &[
        "Spell a word of three or more letters by chaining tiles that touch, across, down or \
         diagonally. Each tile is used at most once per word.",
        "Listed words fill in on the right. A rarer real word that is not listed still scores \
         as a bonus word.",
        "Reach the goal to win; keep going for a higher score until the clock runs out.",
        "The clock pauses while the window is in the background.",
    ],
    controls: &[
        "Type a word and press Enter; its tiles light up while you type if the grid holds it.",
        "Or press on a tile and drag through the others; let go to try the word. Drag back \
         onto the previous tile to take a letter off.",
        "Hint marks the first two tiles of a word you have not found; End round shows every \
         word.",
        "Pick 4x4 or 5x5 above the grid for a new board of that size.",
    ],
    scoring: &[
        "Three- and four-letter words score 1, five letters 2, six letters 3, seven letters \
         5, and eight or more 11.",
    ],
    tips: &[
        "Scan for common endings such as -ED, -ER, -ING and -S near the words you find.",
        "Once you find a word, try its plural or other forms using nearby tiles.",
        "Longer words are worth far more: look for them once the short ones dry up.",
    ],
};

pub(crate) const WORD_SEARCH: HelpContent = HelpContent {
    goal: "Find every word from the list hidden in the letter grid.",
    setup: &["Words run across, down or diagonally, either forward or backward."],
    how_to_play: &[
        "Select a word from its first letter to its last letter.",
        "A correct selection is highlighted and crossed off the list.",
        "The puzzle is solved when every word is found.",
    ],
    controls: &[
        "Drag from a word's first letter to its last, or click the first letter and then the \
         last. Words can be selected in either direction.",
        "While selecting, a grey band follows the pointer along straight lines only.",
        "Found words keep a coloured band on the grid and are crossed off the list beside it.",
        "Choose Small (10 x 10, 8 words), Medium (13 x 13, 12 words) or Large (16 x 16, 16 \
         words) above the grid; changing it starts a new puzzle.",
        "Every puzzle has a theme, shown above the word list.",
    ],
    scoring: &["Find all the words in the fastest time."],
    tips: &[
        "Search for uncommon letters such as Q, Z, X or J first.",
        "Find a word's first letter, then check all eight directions around it.",
    ],
};

/// Controls shared by the arcade games for pausing and starting.
const ARCADE_PAUSE: &str = "P or the Pause button pauses and resumes. The game also pauses \
                            when the window loses focus, and a saved game opens paused.";

pub(crate) const SNAKE: HelpContent = HelpContent {
    goal: "Steer the snake to eat 30 apples without running into a wall or into its own body.",
    setup: &[
        "The snake starts three squares long in a walled field of 20 by 15 squares, with one \
         apple somewhere on it.",
    ],
    how_to_play: &[
        "The snake keeps moving the way its head points. Press an arrow key to turn it.",
        "Each apple eaten makes the snake one square longer, and a new apple appears.",
        "The snake cannot turn straight back on itself.",
        "Running into a wall or any part of the body ends the game. The square the tail is \
         leaving is safe.",
        "The snake speeds up as it eats.",
    ],
    controls: &[
        "Arrow keys or W A S D turn the snake. The first press starts it moving.",
        "Two quick presses between steps both count, for tight turns.",
        ARCADE_PAUSE,
    ],
    scoring: &[
        "Eating the 30th apple wins. Crashing first is a loss.",
        "The most apples eaten in one game is kept as your best.",
    ],
    tips: &[
        "Keep to the edges and leave the middle open while the snake is long.",
        "Plan a way out before reaching for an apple in a corner.",
    ],
};

pub(crate) const BRICK_BREAKER: HelpContent = HelpContent {
    goal: "Knock out every brick in the wall by bouncing the ball off your paddle.",
    setup: &[
        "A wall of 60 bricks stands at the top: six rows of ten. The top row takes two hits.",
        "You have three balls.",
    ],
    how_to_play: &[
        "The ball waits on the paddle until you launch it.",
        "It bounces off the walls, the ceiling, the paddle and the bricks. Each brick it hits \
         loses a hit, and breaks when none are left.",
        "Where the ball lands on the paddle aims it: near the middle sends it up steeply, near \
         the ends sends it off to that side.",
        "The ball speeds up a little with every brick it hits.",
        "If the ball drops past the paddle you lose it, and the next waits on the paddle.",
    ],
    controls: &[
        "Move the mouse over the field to steer the paddle, or hold the Left and Right arrow \
         keys (or A and D).",
        "Click, or press Space, Enter or the Up arrow, to launch the ball.",
        ARCADE_PAUSE,
    ],
    scoring: &[
        "Bricks score 10 points in the bottom row, rising by 10 per row to 60 at the top.",
        "Clearing the wall wins. Losing all three balls is a loss.",
        "Your highest score is kept as your best.",
    ],
    tips: &[
        "Land the ball near an end of the paddle to steer it toward the bricks that are left.",
        "Break a gap through to the top: a ball above the wall clears bricks on its own.",
    ],
};

pub(crate) const BLOCK_DROP: HelpContent = HelpContent {
    goal: "Clear 40 rows by fitting the falling shapes together, before the stack reaches \
           the top.",
    setup: &[
        "The well is 10 squares wide and 20 deep. Shapes made of four squares fall from the \
         top one at a time; the next one shows beside the well.",
        "The seven shapes come in shuffled sets of seven, so each appears once in every set.",
    ],
    how_to_play: &[
        "Slide and turn the falling shape to fit it into the stack. It stops when it lands \
         on the floor or another shape, and the next one appears.",
        "A row filled from wall to wall disappears, and everything above it drops down.",
        "An outline at the bottom shows where the shape will land.",
        "Every 10 rows cleared raises the level, and shapes fall faster.",
        "The game ends when a new shape has no room at the top.",
    ],
    controls: &[
        "Left and Right arrows (or A and D) slide the shape; hold to keep sliding.",
        "Up arrow, W or X turns it clockwise; Z turns it counterclockwise. Against a wall it \
         steps aside to turn.",
        "Down arrow or S drops it one row; Space or Enter drops it all the way.",
        ARCADE_PAUSE,
    ],
    scoring: &[
        "Clearing 1, 2, 3 or 4 rows at once scores 100, 300, 500 or 800 points, times the \
         level.",
        "Dropping a shape scores 1 point per row with Down and 2 per row with Space.",
        "Clearing 40 rows wins. Topping out first is a loss. Your highest score is kept.",
    ],
    tips: &[
        "Keep the stack flat and leave one column open at a side for the long bar: four rows \
         at once score the most.",
        "Glance at the next shape to plan where the falling one should go.",
    ],
};
