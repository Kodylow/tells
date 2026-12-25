# tells

A second look at drafts that a language model wrote or edited.

```console
$ tells verify before.md after.md
  old:1  missing: 40
  new:1  added: 45
  old:1  qualifier: "may" is gone

$ tells check draft.md
draft.md:3:17: "palpable" (editors changed 37 of 73) Cut it, or show the sign of it.
```

## Install

```sh
cargo install tells
```

The program is about 0.5 MB. It has no dependencies, no unsafe code and makes no network calls.

## Use

| Command | What it does |
|---|---|
| `tells verify OLD NEW` | Lists the facts an edit dropped, added, swapped or negated. Exits with 1 if there are any. |
| `tells check FILE...` | Lists the phrases professional editors change most in AI drafts. These are suggestions and exit with 0. Chatbot leftovers, such as "As an AI language model", exit with 1. |

`check` takes files, directories or `-` for stdin. Code, links, block quotes and front matter are skipped. An error exits with 2.

As a library:

```rust
let changes = tells::verify("The export may take 40 ms on large files.", "The export will take 45 ms on large files.");
assert_eq!(changes.len(), 3); // 40 is gone, 45 is new, "may" is gone

assert_eq!(tells::check("The tension was palpable.")[0].fix, "Cut it, or show the sign of it.");
```

## Why `check` says so little

An earlier build scored each draft and listed sentences to rewrite until the score passed. We removed that, for three reasons.

- **It failed nearly everything.** It failed 97% of the AI documents in [slop-detect v6](https://huggingface.co/datasets/VoightKampffLabs/slop-detect-dataset-v6), good or bad. A model did write them, so the verdict was true and useless.
- **It pointed at the wrong things.** We compared its list of 2,044 AI habits with what professional editors changed in 2,362 AI drafts. Editors changed 41% of the flagged phrases, and 35% would be expected by chance.
- **Rarity was the wrong test.** A phrase that models use 20 times more than people do was no more likely to be changed than one they use 4 times more.

So a phrase now stays on the list only if editors changed it clearly more than chance and models use it at least twice as often as people. That leaves 28. On drafts held out from the choice, editors changed 42% of what this rule picks, against 31% by chance.

That is still less than half, which is why a suggestion never fails a draft. In slop-detect v6, `check` found nothing in 63% of AI documents and 90% of human ones.

Most of the edited drafts were fiction, and the rest were short answers. Expect less from it on technical text.

## How well `verify` works

To test `verify`, we planted one error in each of up to 300 human documents from slop-detect v6 for each row, and asked whether each tool noticed. The other tool is [ai-slop-lint](https://github.com/0xBreadguy/ai-slop-lint).

| Planted error | tells | ai-slop-lint `--against` |
|---|--:|--:|
| Number changed | 94% | 81% |
| Number dropped | 80% | 84% |
| Two numbers swapped | 85% | 8% |
| Name replaced | 100% | 5% |
| Two names swapped | 89% | 5% |
| Number invented | 99% | 1% |
| "not" dropped | 96% | 97% |
| "not" added | 97% | 100% |
| "may" became "will" | 84% | 1% |
| "about", "nearly" or "at least" dropped | 75% | 1% |
| "some" or "most" became "all" | 72% | 1% |
| Sentence with a fact dropped | 91% | 91% |
| **Average** | **88%** | **40%** |
| Alarms on light edits by models | 16% | 15% |

Some alarms in the last row are real changes, since models do alter facts. We read some of these alarms while fixing `verify`. On a second set that we did not read, it noticed 88% of errors and raised alarms on 15% of light edits.

## Limits

- `verify` misses about one planted error in eight, so read both versions.
- `check` is a short list of worn phrases. It does not know whether the writing is good.
- Both commands read English only.

## License

The code is under MIT or Apache-2.0, at your choice. The counts in `rules.tsv` come from edits in [LAMP](https://github.com/salesforce/creativity_eval) (BSD 3-Clause) and [Beemo](https://huggingface.co/datasets/toloka/beemo) (MIT).
