#!/bin/sh
# Writes the test databases from three references that fill.py has filled.
# README.md in this directory explains the steps.
#
#   dump.sh postgres > ../data/postgres.sql
#   dump.sh mariadb  > ../data/mariadb.sql
#   dump.sh sqlite   > ../data/sqlite.sql
set -eu
cd "$(dirname "$0")"

# The tables that the takeover reads.
tables='
account_emailaddress auditlog_logentry auth_group auth_group_permissions
auth_permission auth_user auth_user_groups auth_user_user_permissions
authtoken_token django_content_type django_migrations
documents_correspondent documents_customfield documents_customfieldinstance
documents_document documents_document_tags documents_documentbarcode
documents_documenttype documents_note documents_ocrtemplate
documents_ocrtemplatezone documents_paperlesstask documents_savedview
documents_savedviewfilterrule documents_sharelink documents_sharelinkbundle
documents_sharelinkbundle_documents documents_storagepath documents_tag
documents_uisettings documents_workflow documents_workflow_actions
documents_workflow_triggers documents_workflowaction
documents_workflowaction_assign_change_groups
documents_workflowaction_assign_change_users
documents_workflowaction_assign_custom_fields
documents_workflowaction_assign_tags
documents_workflowaction_assign_view_groups
documents_workflowaction_assign_view_users
documents_workflowaction_remove_change_groups
documents_workflowaction_remove_change_users
documents_workflowaction_remove_correspondents
documents_workflowaction_remove_custom_fields
documents_workflowaction_remove_document_types
documents_workflowaction_remove_owners
documents_workflowaction_remove_storage_paths
documents_workflowaction_remove_tags
documents_workflowaction_remove_view_groups
documents_workflowaction_remove_view_users documents_workflowactionemail
documents_workflowactionwebhook documents_workflowrun
documents_workflowtrigger documents_workflowtrigger_filter_has_all_tags
documents_workflowtrigger_filter_has_any_correspondents
documents_workflowtrigger_filter_has_any_document_types
documents_workflowtrigger_filter_has_any_storage_paths
documents_workflowtrigger_filter_has_not_correspondents
documents_workflowtrigger_filter_has_not_document_types
documents_workflowtrigger_filter_has_not_storage_paths
documents_workflowtrigger_filter_has_not_tags
documents_workflowtrigger_filter_has_tags guardian_groupobjectpermission
guardian_userobjectpermission mfa_authenticator
paperless_applicationconfiguration paperless_mail_mailaccount
paperless_mail_mailrule paperless_mail_mailrule_assign_tags
paperless_mail_processedmail socialaccount_socialaccount
socialaccount_socialapp
'

# The secrets of the synthetic accounts, and texts that no test needs. Each
# test writes its own random secrets. The statements run on all three systems.
clean='
UPDATE auth_permission SET name = $$$$;
UPDATE auth_user SET password = $$removed$$ WHERE password LIKE $$pbkdf2%$$;
UPDATE auth_user SET password = $$!$$ WHERE password LIKE $$!%$$;
UPDATE authtoken_token SET "key" = $$removed $$ || user_id;
UPDATE mfa_authenticator SET data = $${"secret": "removed"}$$ WHERE type = $$totp$$;
UPDATE mfa_authenticator SET data = $${"seed": "removed", "used_mask": 2}$$ WHERE type = $$recovery_codes$$;
UPDATE paperless_mail_mailaccount SET password = $$removed$$;
UPDATE paperless_mail_mailaccount SET refresh_token = $$removed$$ WHERE is_token;
UPDATE socialaccount_socialaccount SET uid = $$removed$$, extra_data = $${"userinfo": {"name": "Kilgore"}}$$;
UPDATE paperless_applicationconfiguration SET llm_api_key = $$removed$$, llm_embedding_api_key = $$removed$$, remote_ocr_api_key = $$removed$$;
UPDATE documents_workflowaction SET passwords = $$["removed"]$$ WHERE passwords IS NOT NULL;
UPDATE documents_workflowactionwebhook SET headers = $${"Authorization": "removed"}$$ WHERE headers IS NOT NULL;
'
# A failed task has parts of the program of the reference in its result.
failed="SELECT COUNT(*) FROM documents_paperlesstask WHERE status NOT IN ('success', 'pending')"

case ${1-} in
postgres)
    docker compose stop reference >&2
    psql() { docker compose exec -T postgres psql --username=paperless --quiet --no-align --tuples-only --set=ON_ERROR_STOP=1 "$@"; }
    [ "$(psql --command="$failed")" = 0 ]
    psql --command="$clean" >&2
    set -- $(for table in $tables; do echo "--table=$table"; done)
    docker compose exec -T postgres pg_dump --username=paperless --no-owner --no-privileges --inserts --no-comments "$@" |
        grep -v -e '^--' -e '^\\' -e '^$' -e '^SET .*timeout' -e '^SET default_table_access_method'
    ;;
mariadb)
    docker compose stop reference >&2
    client() { docker compose exec -T -e MYSQL_PWD="$REFERENCE_PASSWORD" mariadb "$@" --user=paperless paperless; }
    [ "$(echo "$failed" | client mariadb --skip-column-names)" = 0 ]
    # The quotes and the operator of the statements above.
    {
        echo "SET sql_mode = 'ANSI_QUOTES,PIPES_AS_CONCAT';"
        echo "$clean" | sed "s/[$][$]/'/g"
    } | client mariadb >&2
    client() { docker compose exec -T -e MYSQL_PWD="$REFERENCE_PASSWORD" mariadb "$@"; }
    # The tables come in the order of their names, and one of them has a column that
    # the server calculates.
    echo "SET foreign_key_checks = 0, sql_mode = 'NO_AUTO_VALUE_ON_ZERO';"
    # Without the triggers and the comments of the program. Its first line is only
    # for its own client.
    client mariadb-dump --user=paperless --no-tablespaces --compact --skip-triggers \
        --skip-extended-insert --skip-no-autocommit paperless $tables |
        grep -v -e '^/\*M\?!' -e '^SET @saved_cs_client' -e '^$'
    ;;
sqlite)
    docker compose stop reference >&2
    docker compose exec -T -e CLEAN="$clean" -e FAILED="$failed" -e TABLES="$tables" tools python -c '
import os, re, sqlite3
source = sqlite3.connect("/data/db.sqlite3")
copy = sqlite3.connect(":memory:")
source.backup(copy)
copy.create_function("REGEXP", 2, lambda pattern, text: text is not None and re.search(pattern, text) is not None, deterministic=True)
assert copy.execute(os.environ["FAILED"]).fetchone()[0] == 0
copy.executescript(re.sub(r"\$\$(.*?)\$\$", lambda text: chr(39) + text[1] + chr(39), os.environ["CLEAN"]))
wanted = set(os.environ["TABLES"].split())
found = {name for (name,) in copy.execute("SELECT name FROM sqlite_master WHERE type = ? AND name NOT LIKE ?", ("table", "sqlite_%"))}
assert wanted <= found, wanted - found
for table in found - wanted:
    copy.execute(f"DROP TABLE \"{table}\"")
copy.commit()
print("\n".join(copy.iterdump()))
'
    ;;
*)
    echo "usage: $0 postgres|mariadb|sqlite" >&2
    exit 2
    ;;
esac
