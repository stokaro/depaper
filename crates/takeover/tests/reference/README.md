# Test databases of the reference

`../data/postgres.sql`, `../data/mariadb.sql` and `../data/sqlite.sql` are databases of paperless-ngx v3.6.3 with synthetic objects of every kind. The tests of this crate take them over. They come from a running container, through its API, its web pages and ordinary database tools. No file of the container image is read.

`../data/answers.json` has what the API of the same installation as `sqlite.sql` answered: all lists and objects, as seen by the users `admin`, `anna` and `bert`, and checksums of the downloads. The pull requests that build the API compare their answers with it after a takeover.

`compose.yaml` starts the container with a mail server and an identity provider. `fill.py` creates the objects. `answers.py` records the answers. `dump.sh` stops the reference, removes the secrets and the texts that no test needs, and writes the tables that the takeover reads.

`../data/files` has the files that `fill.py` makes with its functions `pdf` and `png`. Their checksums are in `answers.json`. The archive files are not there, because the programs of the reference made them.

Create the databases and the answers again:

```sh
export REFERENCE_PASSWORD="$(openssl rand -hex 16)"

export REFERENCE_PROJECT=depaper-reference REFERENCE_ENGINE=postgresql
docker compose up --wait reference tools mail identity
docker compose exec -T tools python - < fill.py
./dump.sh postgres > ../data/postgres.sql
docker compose down --volumes

export REFERENCE_ENGINE=mariadb REFERENCE_DATABASE=mariadb
docker compose up --wait reference tools mail identity
# Without this, the reference refuses the tags "Bank" and "bank" together.
docker compose exec -T mariadb sh -c 'MYSQL_PWD="$MARIADB_PASSWORD" mariadb --user=paperless paperless \
    --execute "ALTER TABLE documents_tag CONVERT TO CHARACTER SET utf8mb4 COLLATE utf8mb4_bin"'
docker compose exec -T tools python - < fill.py
./dump.sh mariadb > ../data/mariadb.sql
docker compose down --volumes

export REFERENCE_ENGINE=sqlite
docker compose up --wait reference tools mail identity
docker compose exec -T tools python - < fill.py
docker compose exec -T tools python - < answers.py > ../data/answers.json
./dump.sh sqlite > ../data/sqlite.sql
docker compose down --volumes
```

Times and random values differ after each run. The tests do not depend on them.

The reference stores parts of its program with a task that failed. `fill.py` lets no task fail, and `dump.sh` stops if it finds one. Never look at the results of failed tasks, in the database or in the answers of the API.

`../data/v2.20.15-migrations.txt` has the names in the table `django_migrations` after a start of v2.20.15, without the ones of `django_celery_results`.
