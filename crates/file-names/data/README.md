# Names and forms of dates

`dates.txt` has the names of months and days, the patterns of dates and the first day of the week for 1,082 locales. The filter `localize_date` uses it, see [`localize.rs`](../src/template/localize.rs), and so does the search for [dates on the paper](../../../docs/imports.md#the-date-on-the-paper).

Two projects are the source:

| Source | What it gives | License |
| --- | --- | --- |
| [Unicode CLDR](https://cldr.unicode.org/) 47 | all names and patterns in `dates.txt` | [Unicode-3.0](LICENSE-UNICODE) |
| [Babel](https://babel.pocoo.org/) 2.18.0, a Python library | the script takes the values of the CLDR out of it, and `localize.rs` follows its rules for the fields of a pattern and the numbers of the weeks | [BSD-3-Clause](LICENSE-BABEL) |

paperless-ngx v3.6.3 writes the same texts, with one exception below. In a comparison with a running instance, all 10,050 dates in 66 languages were equal, with the four lengths and four patterns.

**Do not update the table without a decision.** Each version of the CLDR changes some short names, spaces and dots. A file has such a text in its name, so an update moves files of people who changed nothing.

To write it again, in any environment with Python 3.14:

```sh
pip install babel==2.18.0
python3 dates.py > dates.txt
sha256sum dates.txt
```

The package `babel-2.18.0-py3-none-any.whl` has the SHA-256 checksum `e2b422b277c2b9a9630c1d7903c2a00d0830c409c59ac8cae9081c92f1aeba35`, and `dates.txt` must have `a065d5ca873f8e40f40dc07bbc4540674be3a3ac37b274a271c358df971e9907`.

The lines are explained in [`dates.py`](dates.py).

One difference is on purpose. The letters `LLL` and `ccc` stand for the names of months and days outside a date. After v3.6.3 has written a date in Japanese, for example, these names are Japanese in Norwegian, Dutch and many other languages too, until the next start. This changed 785 of 2,680 such dates in the comparison. Depaper always writes the names of the language, and so does Babel in a new process.
