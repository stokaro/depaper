# The form of stored passwords

Issue: [#24](https://github.com/stokaro/depaper/issues/24). Date: 2026-12-23.

Approval: accepted by the owner on 2026-12-24. The owner gives feedback after a test of the whole result. #24 has no recommendation for the form of new passwords. This record follows from the recommendation of [#145](https://github.com/stokaro/depaper/issues/145), an export that paperless-ngx can import. That issue is still open.

## Decision

Depaper stores a new password in the form of the reference, `pbkdf2_sha256$1000000$<salt>$<hash>`. This is PBKDF2 with HMAC-SHA-256 and the number of rounds of v3.6.3. It checks old passwords in the same form with any number of rounds.

| | A: the form of the reference | B: Argon2id for new passwords |
| --- | --- | --- |
| Old passwords work | yes | yes |
| The way back to the reference | works for each user | users with a new password have to reset it |
| Attack with a stolen database | more rounds than the usual recommendation of 600,000, but graphics cards make the attack faster | graphics cards help less |
| Cost of a sign-in | 0.2 to 0.4 seconds of one processor, no memory | similar time, and memory for each check |
| Code | one algorithm of `ring` | a second algorithm and a rule for the change between them |

The way back decides. A person who tries Depaper on an existing archive must not lose accounts when they return.

The name of the algorithm is a part of the stored text. So a later version can add another algorithm and store a password in the new form at the next sign-in, without a migration.

## Rules that come with it

- An unknown name costs the same time as a wrong password, and so does an old password with fewer rounds.
- A check runs outside of the threads that answer requests, on at most half of the processors.
- The other checks wait up to 30 seconds. The addresses of the clients take turns, and for each address the names of the accounts. So a program that guesses the password of one name does not stop the others, also when a proxy hides the addresses.
- For each check that runs, 64 can wait, which is about 20 seconds of work. When the queue is full, the address with most requests loses its newest one. It gets the answer 503 with `Retry-After`. IPv6 addresses with the same first 48 bits count as one here, because one customer of a provider can have that many.
- The queue treats a name without an account in the same way, because the time must not tell which names exist.
- New passwords have at least 8 characters, are not only digits, are not in a list of common passwords, and are not close to the name or the mail address of the user.

The list has the entries of the first 20,000 in `xato-net-10-million-passwords` of [SecLists](https://github.com/danielmiessler/SecLists) that keep the other rules. SecLists has the MIT License, see [licenses/seclists-MIT.txt](../../licenses/seclists-MIT.txt).
