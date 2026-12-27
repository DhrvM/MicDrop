# Spoken formatting

Say **insert** followed by a punctuation mark or line break while dictating prose. MicDrop leaves ordinary phrases such as “trial period” and “read the next line” alone.

| Say | Result |
| --- | --- |
| Hello insert comma Sam insert period | Hello, Sam. |
| Are we ready insert question mark | Are we ready? |
| Done insert exclamation point | Done! |
| Agenda insert colon hiring insert semicolon planning | Agenda: hiring; planning |
| First insert new line Second | Two adjacent lines |
| First insert new paragraph Second | Two paragraphs separated by a blank line |
| She said insert open quote see you soon insert close quote insert period | She said “see you soon”. |
| The meeting insert open parenthesis tomorrow insert close parenthesis is confirmed | The meeting (tomorrow) is confirmed |
| We need a plan insert em dash today | We need a plan — today |

“Insert full stop” also produces a period. “Insert next line” also starts a line.
If the recognizer writes “insert M dash”, MicDrop also inserts an em dash.
Nested quotes alternate between double and single curly marks. Unmatched
or crossed pairs remain spoken text. Inside a spoken quote, “scratch that”
and “replace X with Y” stay literal, even before you close the quote.

These are explicit commands, so they work with cleanup set to `none`. Code editors and terminals skip this formatting. Snippets keep their exact contents. The parser uses recognized words and punctuation to protect quotes and discussion of commands. Check the draft when the recognizer omits quotation marks or mishears a cue.
