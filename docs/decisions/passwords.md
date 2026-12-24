# The form of stored passwords

Issues: [#24](https://github.com/stokaro/depaper/issues/24), [#265](https://github.com/stokaro/depaper/issues/265). Date: 2026-12-24. Until then, new passwords had the form of the reference.

Approval: the owner asked on 2026-12-24 to work through the backlog, the record follows [#265](https://github.com/stokaro/depaper/issues/265), and the owner gives feedback after a test of the whole result.

## Decision

Depaper stores a new password with Argon2id (RFC 9106), in the usual text form:

```text
$argon2id$v=19$m=65536,t=3,p=1$<salt>$<hash>
```

This is 64 MiB of memory, three passes and one lane, with 16 random bytes of salt and a hash of 32 bytes.

A password from an existing installation has the form of the reference, `pbkdf2_sha256$<rounds>$<salt>$<hash>`. It keeps working, also with other numbers of rounds, up to a [limit](#rules-that-come-with-it). At the next correct sign-in, Depaper stores the same password in the new form. Sessions, tokens and the second factor stay as they are.

| | A: the form of the reference | B: Argon2id |
| --- | --- | --- |
| Old passwords work | yes | yes |
| An export can go back to the reference | the passwords in it can | no |
| Attack with a stolen database | graphics cards make it much faster | each guess needs 64 MiB, so the memory of a graphics card limits how many it tries at the same time |
| Cost of a sign-in | 0.08 to 0.3 seconds of one processor, no memory | 0.06 to 0.3 seconds, and 64 MiB |
| Code | one algorithm of `ring` | a second algorithm, and a rule for the change between them |

Only an export that goes back spoke for A, and the owner decided that no export has to ([exports.md](exports.md)). The way back through the old database does not depend on the form: Depaper does not write to the tables of the reference, so the old passwords are still there.

## The numbers

RFC 9106 recommends 64 MiB and three passes for computers with little memory. It has four lanes there. Lanes save time only with a thread for each of them, and Depaper gives one thread to a check, so it has one lane. OWASP names 19 MiB with two passes as the least.

Measured on 2026-12-24 in a container with one processor and 1 GB of memory, on a Mac with an ARM processor (M-series). The algorithms took turns, and each value is the median of 21 runs.

| Algorithm | Time of the processor |
| --- | --- |
| PBKDF2, 1,000,000 rounds (the reference) | 79 ms |
| Argon2id, 19 MiB, 2 passes | 10 ms |
| Argon2id, 46 MiB, 1 pass | 16 ms |
| Argon2id, 64 MiB, 2 passes | 45 ms |
| **Argon2id, 64 MiB, 3 passes** | **66 ms** |
| Argon2id, 128 MiB, 2 passes | 96 ms |

On a busy computer with a slower processor (AMD Ryzen 7 PRO 8840HS), PBKDF2 and the chosen numbers both took 180 to 280 ms, and none of them was always the faster one. So a sign-in takes about as long as before. More memory would not fit next to the text recognition on a small computer, because several checks run at the same time. A small computer such as a Raspberry Pi was not measured.

A later version can change the numbers without a migration, because each stored text has its own. It checks the old ones, and stores the new ones at the next sign-in. Whoever changes them has to think of two things: a wrong password with other numbers takes another time, which tells that the account exists, and the limits below have to stay above the old and the new numbers.

## The library

`argon2` 0.6.0 of the RustCrypto project, under the MIT License or Apache-2.0. It brings the text form with it. The random salt comes from `ring`, as every other random value.

| Crate | License | `unsafe` | Time for 64 MiB, 3 passes | Remarks |
| --- | --- | --- | --- | --- |
| `argon2` 0.6.0 | MIT or Apache-2.0 | for AVX2 and for the parts of its memory | 66 ms | **chosen.** Several maintainers, the most used one here, last release in August 2026. If the system refuses the memory, the request fails and the server goes on. |
| `orion` 0.18.2 | MIT | none | 76 ms, and on the AMD processor about 1.5 times as long as `argon2` | A whole library of algorithms. If the system refuses the memory, the server ends. |
| `rust-argon2` 3.0.0 | MIT or Apache-2.0 | for its memory | 83 ms | Last release in July 2025 |
| `dryoc` 2.1.2 | MIT | in parts of the library | 66 ms | A port of libsodium with much more than we need |
| `argon2-kdf`, `libsodium-rs` | MIT | bindings to C | not measured | C code behind bindings, without an advantage for us |

Speed counts here. An attacker uses the fastest program, so a slow one only takes time from the user. The own crates of Depaper still forbid `unsafe` code.

## Rules that come with it

- An unknown name costs the same time as a wrong password. A wrong password in the old form needs the old check and the time of a new one, because a right one is stored again. So as long as any account has the old form, every wrong password and every unknown name costs both, and so does the right password of a user who is not active. A right password in the new form that opens the account never waits for the old check.
- The time still tells one thing to everybody who can measure it: whether at least one account has an old password, and when the last one is gone. It does not tell whose password that is.
- An old password with fewer rounds than 1,000,000 costs the same as one with all of them.
- Depaper replaces the stored text only if it is still the one that was checked, and only for an active user. If a user signs in twice at the same moment with an old password, the second sign-in is checked again with the new text. If somebody changes the password during the check, the new password wins.
- If the database cannot store the new form, for example on a full disk, the sign-in works, and the log has a warning. It is the same if another program has a lock on the accounts: a sign-in gives up after about a second, and the next one tries again. One sign-in at a time stores a new form, so the others do not take the connections of other requests.
- Depaper does not check a stored text that asks for too much, because one sign-in could stop the server. The limits are 256 MiB and 12 passes for Argon2, and 10,000,000 rounds for the old form, which has 1,000,000 in v3.6.3. A text that gives the same number twice, or a hash in the old form that does not have 32 bytes, is refused too. Every password is wrong for such an account. The log names the ID of the user, and an administrator has to set a new password.
- The character 0 is not possible in a password. The old form cannot tell a short password from the same one with this character at its end, and the new form can. So a sign-in with it could lock the user out.
- A check runs outside of the threads that answer requests, on at most half of the processors and **never more than four at the same time**. So all checks together use at most 256 MiB, also on a large computer. New passwords wait in the same queue.
- The other checks wait up to 30 seconds. The addresses of the clients take turns, and for each address the names of the accounts. So a program that guesses the password of one name does not stop the others, also when a proxy hides the addresses.
- For each check that runs, 64 can wait, which is about 4 to 30 seconds of work. When the queue is full, the address with most requests loses its newest one. It gets the answer 503 with `Retry-After`. IPv6 addresses with the same first 48 bits count as one here, because one customer of a provider can have that many.
- The queue treats a name without an account in the same way, because the time must not tell which names exist.
- New passwords have at least 8 characters, are not only digits, are not in a list of common passwords, and are not close to the name or the mail address of the user.

## Measured on the server

On the same Mac, with `GET /api/ui_settings/` and Basic, on 2026-12-24. The names took turns, and each value is the median of 200 wrong passwords, on one processor.

| Name | While one account has the old form | When all have the new form |
| --- | --- | --- |
| account with the old form | 136.7 ms | |
| account with the new form | 136.4 ms | 62.4 ms |
| no such account | 136.4 ms | 62.3 ms |

The first sign-in with an old password took 160 ms, and each later one 60 to 70 ms.

For the memory, a container had 1 GB without swap, and requests with wrong passwords for one name came at the same time from one address. Two other users signed in from the same address meanwhile.

| Processors | Wrong passwords | Checks at the same time | Most memory of the server | Sign-in of the others |
| --- | --- | --- | --- | --- |
| 1 | 200 | 1 | 97 MB | 0.2 s |
| 8 | 200 | 4 | 301 MB | 0.2 s |
| 8 | 2,000 | 4 | 307 MB | 0.2 s |

The server did not stop in any of the runs. A system that has given the memory and then runs out of it ends a program without an error, so the limit of four checks is what protects a small computer. If the wrong passwords use many names from the address of the user, the user can still get a 503, see [#237](https://github.com/stokaro/depaper/issues/237).

The list has the entries of the first 20,000 in `xato-net-10-million-passwords` of [SecLists](https://github.com/danielmiessler/SecLists) that keep the other rules. SecLists has the MIT License, see [licenses/seclists-MIT.txt](../../licenses/seclists-MIT.txt).
