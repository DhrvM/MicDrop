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

“Insert full stop” also produces a period. “Insert next line” also starts a line.

These are explicit commands, so they work with cleanup set to `none`. Code editors and terminals skip this formatting. Snippets keep their exact contents. The parser uses recognized words and punctuation to protect quotes and discussion of commands. Check the draft when the recognizer omits quotation marks or mishears a cue.
