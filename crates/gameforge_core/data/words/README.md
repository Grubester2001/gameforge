# Word lists

Built from SCOWL (Spell Checker Oriented Word Lists) 2020.12.07 by Kevin Atkinson, from
the `english-words` and `american-words` lists. SCOWL's copyright and permission notice
is in [SCOWL-COPYRIGHT.txt](SCOWL-COPYRIGHT.txt) and must travel with these files.

| File | Contents |
| --- | --- |
| `common.txt` | Words at SCOWL size 35 or below: everyday words most players know. |
| `extra.txt` | Words at sizes 40 to 60 that are not in `common.txt`: real but rarer words. |
| `anagram_bases.txt` | Seven-letter words at size 20 or below whose letters spell 15 to 60 words of `common.txt` (seven letters or fewer). |

Only words of 3 to 10 lowercase letters a to z are kept, so words with capitals,
apostrophes or accents are left out. A short list of vulgar words and slurs, with their
plain inflections, was removed from every file.

## Format

Each line of `common.txt` and `extra.txt` holds every word of one length, sorted and run
together with no separator: line 1 holds the 3-letter words, line 2 the 4-letter words,
and so on to 10 letters. Fixed widths let the program binary-search a line in place
without splitting it. `anagram_bases.txt` is one line of seven-letter words in the same
style.
