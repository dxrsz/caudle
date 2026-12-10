# Task: word statistics

Write a Caudle program that reads text from standard input and prints statistics
about its words, exactly as described here.

A **word** is a longest possible run of ASCII letters (`a`-`z`, `A`-`Z`). Every
other byte separates words. Words are compared without regard to case and are
printed in lower case. `Don't` is the two words `don` and `t`.

## Output

```
LINES n
WORDS n
UNIQUE n
TOP
word count
...
LONGEST word
LENGTHS
length count
...
```

- `LINES`: the number of input lines (empty lines count).
- `WORDS`: the total number of words. `UNIQUE`: the number of distinct words.
- After `TOP`: the 10 most frequent words, most frequent first, one per line as
  `word count`. Words with equal counts are ordered alphabetically (plain
  byte order of the lower-case word). Fewer lines if there are fewer than 10
  distinct words.
- `LONGEST`: the longest word. If several share that length, the
  alphabetically first. If there are no words, print `LONGEST -`.
- After `LENGTHS`: one line per word length that occurs, shortest first, as
  `length count`, where count is the number of words (not distinct words) of
  that length.

Inputs have at most 1,000 lines and 6,000 words.

## Example

Input:

```
The cat and the hat.
A cat's hat -- THE END
```

Output:

```
LINES 2
WORDS 11
UNIQUE 7
TOP
the 3
cat 2
hat 2
a 1
and 1
end 1
s 1
LONGEST and
LENGTHS
1 2
3 9
```
