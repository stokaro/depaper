// Written by `pnpm generate` from the files in api/. Do not edit.

export interface paths {
    "/api/bulk_edit_objects/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["bulk_edit_objects_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/config/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["config_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/config/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["config_retrieve"];
        put: operations["config_update"];
        post?: never;
        delete: operations["config_destroy"];
        options?: never;
        head?: never;
        patch: operations["config_partial_update"];
        trace?: never;
    };
    "/api/correspondents/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["correspondents_list"];
        put?: never;
        post: operations["correspondents_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/correspondents/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["correspondents_retrieve"];
        put: operations["correspondents_update"];
        post?: never;
        delete: operations["correspondents_destroy"];
        options?: never;
        head?: never;
        patch: operations["correspondents_partial_update"];
        trace?: never;
    };
    "/api/custom_fields/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["custom_fields_list"];
        put?: never;
        post: operations["custom_fields_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/custom_fields/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["custom_fields_retrieve"];
        put: operations["custom_fields_update"];
        post?: never;
        delete: operations["custom_fields_destroy"];
        options?: never;
        head?: never;
        patch: operations["custom_fields_partial_update"];
        trace?: never;
    };
    "/api/document_types/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["document_types_list"];
        put?: never;
        post: operations["document_types_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/document_types/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["document_types_retrieve"];
        put: operations["document_types_update"];
        post?: never;
        delete: operations["document_types_destroy"];
        options?: never;
        head?: never;
        patch: operations["document_types_partial_update"];
        trace?: never;
    };
    "/api/documents/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["documents_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/bulk_download/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_bulk_download_bulk_download"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/bulk_edit/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_bulk_edit_bulk_edit"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/chat/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_chat_chat"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/counts/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_counts_counts"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/delete/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_delete_delete_documents"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/edit_pdf/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_edit_pdf_edit_pdf"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/email/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_email_email_documents"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/merge/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_merge_merge"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/merge_as_versions/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_merge_as_versions_merge_as_versions"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/next_asn/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["documents_next_asn_next_asn_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/post_document/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_post_document_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/remove_password/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_remove_password_remove_password"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/reprocess/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_reprocess_reprocess_documents"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/rotate/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_rotate_rotate"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/run_zone_ocr/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_run_zone_ocr_run_zone_ocr_bulk"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/selection_data/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_selection_data_selection_data"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["documents_retrieve"];
        put: operations["documents_update"];
        post?: never;
        delete: operations["documents_destroy"];
        options?: never;
        head?: never;
        patch: operations["documents_partial_update"];
        trace?: never;
    };
    "/api/documents/{id}/ai_suggestions/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["documents_ai_suggestions_ai_suggestions_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/download/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["documents_download_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/edit_pdf/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_edit_pdf_edit_file"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/email/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_email_email_document"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/history/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["documents_history_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/metadata/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["documents_metadata_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/notes/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["documents_notes_list"];
        put?: never;
        post: operations["documents_notes_create"];
        delete: operations["documents_notes_destroy"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/preview/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["documents_preview_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/remove_password/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_remove_password_unlock_file"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/root/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["documents_root_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/run-zone-ocr/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_run-zone-ocr_run_zone_ocr"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/share_links/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["documents_share_links_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/share_links/create/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_share_links_create_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/suggestions/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["documents_suggestions_suggestions_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/thumb/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["documents_thumb_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/update_version/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_update_version_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/versions/add/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["documents_versions_add_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/documents/{id}/versions/{version_id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        delete: operations["documents_versions_destroy"];
        options?: never;
        head?: never;
        patch: operations["documents_versions_partial_update"];
        trace?: never;
    };
    "/api/groups/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["groups_list"];
        put?: never;
        post: operations["groups_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/groups/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["groups_retrieve"];
        put: operations["groups_update"];
        post?: never;
        delete: operations["groups_destroy"];
        options?: never;
        head?: never;
        patch: operations["groups_partial_update"];
        trace?: never;
    };
    "/api/logs/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["logs_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/logs/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["logs_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/mail_accounts/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["mail_accounts_list"];
        put?: never;
        post: operations["mail_accounts_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/mail_accounts/test/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["mail_accounts_test_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/mail_accounts/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["mail_accounts_retrieve"];
        put: operations["mail_accounts_update"];
        post?: never;
        delete: operations["mail_accounts_destroy"];
        options?: never;
        head?: never;
        patch: operations["mail_accounts_partial_update"];
        trace?: never;
    };
    "/api/mail_accounts/{id}/process/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["mail_accounts_process_process"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/mail_rules/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["mail_rules_list"];
        put?: never;
        post: operations["mail_rules_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/mail_rules/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["mail_rules_retrieve"];
        put: operations["mail_rules_update"];
        post?: never;
        delete: operations["mail_rules_destroy"];
        options?: never;
        head?: never;
        patch: operations["mail_rules_partial_update"];
        trace?: never;
    };
    "/api/oauth/callback/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["oauth_callback_return"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/ocr_templates/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["ocr_templates_list"];
        put?: never;
        post: operations["ocr_templates_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/ocr_templates/document-page-image/{doc_id}/{page}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["ocr_templates_document-page-image_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/ocr_templates/test-zone/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["ocr_templates_test-zone_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/ocr_templates/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["ocr_templates_retrieve"];
        put: operations["ocr_templates_update"];
        post?: never;
        delete: operations["ocr_templates_destroy"];
        options?: never;
        head?: never;
        patch: operations["ocr_templates_partial_update"];
        trace?: never;
    };
    "/api/processed_mail/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["processed_mail_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/processed_mail/bulk_delete/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["processed_mail_bulk_delete_bulk_delete"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/processed_mail/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["processed_mail_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/profile/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["profile_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch: operations["profile_partial_update"];
        trace?: never;
    };
    "/api/profile/disconnect_social_account/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["profile_disconnect_social_account_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/profile/generate_auth_token/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["profile_generate_auth_token_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/profile/social_account_providers/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["profile_social_account_providers_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/profile/totp/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["profile_totp_retrieve"];
        put?: never;
        post: operations["profile_totp_create"];
        delete: operations["profile_totp_destroy"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/release_notes/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["release_notes_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/remote_version/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["remote_version_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/saved_views/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["saved_views_list"];
        put?: never;
        post: operations["saved_views_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/saved_views/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["saved_views_retrieve"];
        put: operations["saved_views_update"];
        post?: never;
        delete: operations["saved_views_destroy"];
        options?: never;
        head?: never;
        patch: operations["saved_views_partial_update"];
        trace?: never;
    };
    "/api/search/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["search_search"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/search/autocomplete/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["search_autocomplete_autocomplete"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/share_link_bundles/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["share_link_bundles_list"];
        put?: never;
        post: operations["share_link_bundles_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/share_link_bundles/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["share_link_bundles_retrieve"];
        put?: never;
        post?: never;
        delete: operations["share_link_bundles_destroy"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/share_link_bundles/{id}/rebuild/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["share_link_bundles_rebuild_rebuild_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/share_links/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["share_links_list"];
        put?: never;
        post: operations["share_links_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/share_links/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["share_links_retrieve"];
        put?: never;
        post?: never;
        delete: operations["share_links_destroy"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/statistics/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["statistics_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/status/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["status_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/storage_paths/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["storage_paths_list"];
        put?: never;
        post: operations["storage_paths_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/storage_paths/test/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["storage_paths_test_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/storage_paths/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["storage_paths_retrieve"];
        put: operations["storage_paths_update"];
        post?: never;
        delete: operations["storage_paths_destroy"];
        options?: never;
        head?: never;
        patch: operations["storage_paths_partial_update"];
        trace?: never;
    };
    "/api/tags/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["tags_list"];
        put?: never;
        post: operations["tags_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/tags/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["tags_retrieve"];
        put: operations["tags_update"];
        post?: never;
        delete: operations["tags_destroy"];
        options?: never;
        head?: never;
        patch: operations["tags_partial_update"];
        trace?: never;
    };
    "/api/tasks/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["tasks_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/tasks/acknowledge/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["tasks_acknowledge_acknowledge"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/tasks/active/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["tasks_active_active_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/tasks/cancel/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["tasks_cancel_cancel"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/tasks/run/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["tasks_run_run"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/tasks/status_counts/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["tasks_status_counts_status_counts"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/tasks/summary/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["tasks_summary_summary_list"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/tasks/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["tasks_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/tasks/{id}/original/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["tasks_original_retrieve"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/token/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["token_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/trash/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["trash_list"];
        put?: never;
        post: operations["trash_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/trash/restore/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["trash_restore_start_restore"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/trash/restore/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["trash_restore_restore_status"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/ui_settings/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["ui_settings_retrieve"];
        put?: never;
        post: operations["ui_settings_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/ui_settings/first_visit/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["ui_settings_first_visit_first_visit"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/users/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["users_list"];
        put?: never;
        post: operations["users_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/users/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["users_retrieve"];
        put: operations["users_update"];
        post?: never;
        delete: operations["users_destroy"];
        options?: never;
        head?: never;
        patch: operations["users_partial_update"];
        trace?: never;
    };
    "/api/users/{id}/deactivate_totp/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["users_deactivate_totp_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/workflow_actions/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["workflow_actions_list"];
        put?: never;
        post: operations["workflow_actions_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/workflow_actions/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["workflow_actions_retrieve"];
        put: operations["workflow_actions_update"];
        post?: never;
        delete: operations["workflow_actions_destroy"];
        options?: never;
        head?: never;
        patch: operations["workflow_actions_partial_update"];
        trace?: never;
    };
    "/api/workflow_triggers/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["workflow_triggers_list"];
        put?: never;
        post: operations["workflow_triggers_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/workflow_triggers/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["workflow_triggers_retrieve"];
        put: operations["workflow_triggers_update"];
        post?: never;
        delete: operations["workflow_triggers_destroy"];
        options?: never;
        head?: never;
        patch: operations["workflow_triggers_partial_update"];
        trace?: never;
    };
    "/api/workflows/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["workflows_list"];
        put?: never;
        post: operations["workflows_create"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/workflows/schedule_preview/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: operations["workflows_schedule_preview_preview"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/workflows/{id}/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: operations["workflows_retrieve"];
        put: operations["workflows_update"];
        post?: never;
        delete: operations["workflows_destroy"];
        options?: never;
        head?: never;
        patch: operations["workflows_partial_update"];
        trace?: never;
    };
}
export type webhooks = Record<string, never>;
export interface components {
    schemas: {
        /** @description Model proposals for the current user. The server never applies the answer. */
        AISuggestions: {
            correspondents: number[];
            dates: string[];
            document_types: number[];
            storage_paths: number[];
            suggested_correspondents: string[];
            suggested_document_types: string[];
            suggested_storage_paths: string[];
            suggested_tags: string[];
            tags: number[];
            title: string;
        };
        AcknowledgeTasksRequest: {
            all?: boolean;
            /** @description Only Depaper has it. The parameters of the list of tasks. With them, `all` means the tasks that pass, and not every task. */
            filters?: {
                [key: string]: unknown;
            };
            tasks?: number[];
        };
        AcknowledgedTasks: {
            /**
             * Format: uint64
             * @description How many tasks it was
             */
            result: number;
        };
        ApplicationConfiguration: {
            ai_enabled: boolean | null;
            /**
             * Format: uri
             * @description The address of the logo that is saved here
             */
            app_logo: string | null;
            app_title: string | null;
            /** @enum {string|null} */
            archive_file_generation: "auto" | "always" | "never" | null;
            barcode_asn_prefix: string | null;
            barcode_dpi: number | null;
            barcode_enable_asn: boolean | null;
            barcode_enable_tag: boolean | null;
            barcode_enable_tiff_support: boolean | null;
            barcode_max_pages: number | null;
            barcode_retain_split_pages: boolean | null;
            barcode_store_values: boolean | null;
            barcode_string: string | null;
            /** @description A text with a JSON object */
            barcode_tag_mapping: string | null;
            barcode_tag_split: boolean | null;
            barcode_upscale: number | null;
            barcodes_enabled: boolean | null;
            /** @enum {string|null} */
            color_conversion_strategy: "LeaveColorUnchanged" | "RGB" | "UseDeviceIndependentColor" | "Gray" | "CMYK" | null;
            deskew: boolean | null;
            /** @description The names of the variables `PAPERLESS_…` that are set in the environment or in the configuration file */
            externally_configured_variables: string[];
            id: number;
            image_dpi: number | null;
            language: string | null;
            /** @description Only asterisks, if there is a secret */
            llm_api_key: string | null;
            /** @enum {string|null} */
            llm_backend: "openai-like" | "ollama" | null;
            llm_context_size: number | null;
            /** @description Only asterisks, if there is a secret */
            llm_embedding_api_key: string | null;
            /** @enum {string|null} */
            llm_embedding_backend: "openai-like" | "huggingface" | "ollama" | null;
            llm_embedding_chunk_size: number | null;
            llm_embedding_endpoint: string | null;
            llm_embedding_model: string | null;
            llm_endpoint: string | null;
            llm_model: string | null;
            llm_output_language: string | null;
            llm_request_timeout: number | null;
            max_image_pixels: number | null;
            /** @enum {string|null} */
            mode: "auto" | "force" | "redo" | "off" | null;
            /** @enum {string|null} */
            output_type: "pdf" | "pdfa" | "pdfa-1" | "pdfa-2" | "pdfa-3" | null;
            pages: number | null;
            /** @description Only asterisks, if there is a secret */
            remote_ocr_api_key: string | null;
            remote_ocr_endpoint: string | null;
            /** @enum {string|null} */
            remote_ocr_engine: "azureai" | null;
            /** @enum {string|null} */
            remote_ocr_mode: "always" | "workflow_only" | null;
            rotate_pages: boolean | null;
            rotate_pages_threshold: number | null;
            /** @description Only Depaper has this. For each setting above, which value counts now and where it comes from */
            settings_in_use: {
                [key: string]: components["schemas"]["SettingInUse"];
            };
            /** @enum {string|null} */
            unpaper_clean: "clean" | "clean-final" | "none" | null;
            /** @description A text with a JSON object */
            user_args: string | null;
        };
        ApplicationConfigurationRequest: {
            ai_enabled?: boolean | null;
            /** Format: binary */
            app_logo?: string | null;
            app_title?: string | null;
            /** @enum {string|null} */
            archive_file_generation?: "auto" | "always" | "never" | null;
            barcode_asn_prefix?: string | null;
            barcode_dpi?: number | null;
            barcode_enable_asn?: boolean | null;
            barcode_enable_tag?: boolean | null;
            barcode_enable_tiff_support?: boolean | null;
            barcode_max_pages?: number | null;
            barcode_retain_split_pages?: boolean | null;
            barcode_store_values?: boolean | null;
            barcode_string?: string | null;
            barcode_tag_mapping: string | null;
            barcode_tag_split?: boolean | null;
            barcode_upscale?: number | null;
            barcodes_enabled?: boolean | null;
            /** @enum {string|null} */
            color_conversion_strategy?: "LeaveColorUnchanged" | "RGB" | "UseDeviceIndependentColor" | "Gray" | "CMYK" | null;
            deskew?: boolean | null;
            image_dpi?: number | null;
            language?: string | null;
            llm_api_key?: string | null;
            /** @enum {string|null} */
            llm_backend?: "openai-like" | "ollama" | null;
            llm_context_size?: number | null;
            llm_embedding_api_key?: string | null;
            /** @enum {string|null} */
            llm_embedding_backend?: "openai-like" | "huggingface" | "ollama" | null;
            llm_embedding_chunk_size?: number | null;
            llm_embedding_endpoint?: string | null;
            llm_embedding_model?: string | null;
            llm_endpoint?: string | null;
            llm_model?: string | null;
            llm_output_language?: string | null;
            llm_request_timeout?: number | null;
            max_image_pixels?: number | null;
            /** @enum {string|null} */
            mode?: "auto" | "force" | "redo" | "off" | null;
            /** @enum {string|null} */
            output_type?: "pdf" | "pdfa" | "pdfa-1" | "pdfa-2" | "pdfa-3" | null;
            pages?: number | null;
            remote_ocr_api_key?: string | null;
            remote_ocr_endpoint?: string | null;
            /** @enum {string|null} */
            remote_ocr_engine?: "azureai" | null;
            /** @enum {string|null} */
            remote_ocr_mode?: "always" | "workflow_only" | null;
            rotate_pages?: boolean | null;
            rotate_pages_threshold?: number | null;
            /** @enum {string|null} */
            unpaper_clean?: "clean" | "clean-final" | "none" | null;
            user_args: string | null;
        };
        AuthenticatorAppRequest: {
            code: string;
            secret: string;
        };
        AuthenticatorAppResult: {
            /** @description Each code replaces the app once. No other answer has them. */
            recovery_codes: string[] | null;
            /** @description Whether the code was right */
            success: boolean;
        };
        Barcode: {
            format: string;
            /**
             * Format: int32
             * @description Counted from 1
             */
            page: number;
            value: string;
        };
        BulkDownloadRequest: {
            /** @description With `true`, all documents that pass the `filters` are selected, except the `excluded_documents`. Otherwise `documents` has the IDs. */
            all?: boolean;
            /**
             * @description How the files are packed. Few programs outside of 7-Zip and Python read `bzip2` and `lzma`. `none` if it is missing.
             * @enum {string}
             */
            compression?: "none" | "deflated" | "bzip2" | "lzma";
            /**
             * @description `archive`: the archive file of each document, or the original if there is none. `originals`: the original. `both`: all of them, in the folders `archive` and `originals`. `archive` if it is missing.
             * @enum {string}
             */
            content?: "archive" | "originals" | "both";
            documents?: number[];
            excluded_documents?: number[];
            /** @description The parameters of the list of documents. `all` needs them, and an empty object finds all documents. With a search, send the `ordering` of the list too. Without it, or with an order by `score`, the weak documents that such a list leaves out are not selected. A list with another order shows them. */
            filters?: {
                [key: string]: unknown;
            };
            /** @description Names the files like the ones in the media folder, with their subfolders */
            follow_formatting?: boolean;
        };
        BulkEditDocumentsRequest: {
            /** @description With `true`, all documents that pass the `filters` are selected, except the `excluded_documents`. Otherwise `documents` has the IDs. */
            all?: boolean;
            documents?: number[];
            excluded_documents?: number[];
            /** @description Only with `all`: the number of documents that the user has seen in the selection. If the selection has another number now, the answer is 409, and nothing changes. Only Depaper has it. */
            expected_count?: number | null;
            /** @description The parameters of the list of documents. `all` needs them, and an empty object finds all documents. With a search, send the `ordering` of the list too. Without it, or with an order by `score`, the weak documents that such a list leaves out are not selected. A list with another order shows them. */
            filters?: {
                [key: string]: unknown;
            };
            /** @description Whether a user has started this in the web interface. The record of the task shows it. */
            from_webui?: boolean;
            /** @enum {string} */
            method: "set_correspondent" | "set_document_type" | "set_storage_path" | "add_tag" | "remove_tag" | "modify_tags" | "modify_custom_fields" | "set_permissions" | "run_workflow" | "delete" | "reprocess" | "rotate" | "merge" | "edit_pdf" | "remove_password" | "split" | "delete_pages";
            parameters?: {
                /** @description For `modify_custom_fields`, which needs `remove_custom_fields` too. A list of IDs, or an object with the ID and the new value of each field. With a list, a document that has the field keeps its value. */
                add_custom_fields?: unknown;
                /** @description For `modify_tags`, which needs `add_tags` and `remove_tags` */
                add_tags?: number[];
                /** @description Whether a document whose original is no PDF is there with its archive file. Otherwise it is left out. */
                archive_fallback?: boolean;
                /** @description For the operation with this name. Null takes it away. */
                correspondent?: number | null;
                /** @description For `rotate`. A multiple of 90. */
                degrees?: number;
                /** @description Whether the old document goes to the trash after all new ones are there. A single new document gets its archive serial number. It has no meaning with `update_document`. */
                delete_original?: boolean;
                /** @description Whether the documents whose pages are in the new one go to the trash after it is there. The new one gets an archive serial number of them then: the one of `metadata_document_id`, or else the first. */
                delete_originals?: boolean;
                /** @description For the operation with this name. Null takes it away. */
                document_type?: number | null;
                /** @description For remove_tag and modify_tags. Only these tags may be removed, including descendants. A further removal returns 409 before queuing or stops the task. */
                expected_removed_tags?: number[];
                /** @description For `run_workflow`. With `false`, the workflow runs for all of the documents, and not only for the ones that fit such a trigger. */
                filter_documents?: boolean;
                /** @description Whether a new document gets the title, the date, the correspondent, the type, the storage path, the tags, the custom fields and the permissions of the old one. `true` if it is missing. */
                include_metadata?: boolean;
                /** @description For `set_permissions`. With `true`, the new permissions come to the old ones, and `owner` is only for documents without an owner. With `false`, the new ones take the place of the old ones. */
                merge?: boolean;
                /** @description The document that gives its values to the new one. It is one of `documents`. The title gets the addition ` (merged)`. */
                metadata_document_id?: number | null;
                /** @description The pages of the result in their new order. A page that is not here is left out. */
                operations?: {
                    /** @description The new file that gets the page, from 0. Each number up to the highest one needs a page. */
                    doc?: number;
                    /** @description The number of the page, from 1 */
                    page: number;
                    /** @description A multiple of 90. The page turns to the right by it, in addition to the turn that it has. */
                    rotate?: number;
                }[];
                /** @description For `set_permissions`. Null takes the owner away. Without this field, each document keeps its owner. */
                owner?: number | null;
                /** @description For `split`, comma-separated page numbers or ranges like `1,2-4`. For `delete_pages`, a list of page numbers. Both count from 1. */
                pages?: unknown;
                /** @description For `remove_password`. Depaper does not store it. */
                password?: string;
                /** @description Request external OCR for eligible files in workflow_only mode. The service needs local approval. Without it, the worker reads the document locally. */
                remote_ocr?: boolean;
                /** @description For `modify_custom_fields` */
                remove_custom_fields?: number[];
                /** @description For `modify_tags`, which needs `add_tags` and `remove_tags` */
                remove_tags?: number[];
                /** @description For `set_permissions`, which needs this, `owner` or both. A list that is missing here stays as it is. */
                set_permissions?: {
                    change?: {
                        groups?: number[] | null;
                        users?: number[] | null;
                    };
                    view?: {
                        groups?: number[] | null;
                        users?: number[] | null;
                    };
                };
                /**
                 * @description Which file is read. `latest_version`: the newest one of the document. `explicit_selection`: exactly the one with this ID. It can be the ID of an older version, and the ID of a document is also the one of its first file. `latest_version` if it is missing.
                 * @enum {string}
                 */
                source_mode?: "latest_version" | "explicit_selection";
                /** @description For the operation with this name. Null takes it away. */
                storage_path?: number | null;
                /** @description For `add_tag` and `remove_tag` */
                tag?: number;
                /** @description With `true`, the result is a new version of the document. Otherwise it is a new document. */
                update_document?: boolean;
                /** @description For `run_workflow`. The workflow must be turned on and have a trigger of type 5. */
                workflow?: number;
            };
        };
        BulkEditObjectsRequest: {
            /** @description With `true`, all objects that pass the `filters` are selected, except the ones that you may not change or delete. Otherwise `objects` has the IDs. */
            all?: boolean;
            /** @description Only for `delete`: everything that may go, with the tags below the selected ones. If another object would go too, the answer is 409, and nothing changes. Only Depaper has it. */
            expected_ids?: number[];
            /** @description The parameters of the list of these objects. `all` needs them. An empty object finds everything. */
            filters?: {
                [key: string]: unknown;
            };
            /** @description With `true`, the new `permissions` come to the old ones, and `owner` is only for objects without an owner. With `false`, the new ones take the place of the old ones. */
            merge?: boolean;
            /** @enum {string} */
            object_type: "tags" | "correspondents" | "document_types" | "storage_paths";
            objects?: number[];
            /** @enum {string} */
            operation: "set_permissions" | "delete";
            owner?: number | null;
            permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
        };
        BulkEditResult: {
            /**
             * @description Only with the parameter `changed_ids`: the objects that the request has
             *     changed or deleted, also tags below the selected ones
             */
            changed_ids?: number[];
            /**
             * @description Only with the parameter `changed_ids`: the changed objects that you
             *     cannot see anymore
             */
            hidden_ids?: number[];
            /** @description `OK` */
            result: string;
        };
        BulkEditStarted: {
            /** @description `OK` */
            result: string;
            /** @description The task that does the work. It is over when the task is */
            task_id: string;
        };
        CancelTasksRequest: {
            /** @description Cancel all pending readings */
            all?: boolean;
            /** @description Superusers can include tasks owned by other users */
            everyone?: boolean;
            /** @description IDs of pending readings or page operations */
            tasks?: number[];
        };
        CanceledTasks: {
            /**
             * Format: uint64
             * @description The number that were still waiting and are now revoked.
             */
            canceled: number;
        };
        ChatStreamingRequest: {
            document_id?: number | null;
            q: string;
        };
        Correspondent: {
            /**
             * Format: int64
             * @description Missing in the answer to a creation.
             */
            document_count?: number;
            /** Format: int64 */
            id: number;
            is_insensitive: boolean;
            /**
             * Format: date
             * @description The newest date of the documents that the user can see. A list has it
             *     only on request, and the answer to a change never.
             */
            last_correspondence?: string | null;
            match: string;
            /** Format: int32 */
            matching_algorithm: number;
            name: string;
            owner: number | null;
            /** @description Only with `full_perms` */
            permissions?: {
                change: {
                    groups: number[];
                    users: number[];
                };
                view: {
                    groups: number[];
                    users: number[];
                };
            };
            slug: string;
            /** @description Only with the parameter `user_access`. What the user may do with this object: see it, change it, delete it, and give it another owner or share it. The rights for the kind count too. `view` is false only in the answer to a change that took the own access away. */
            user_access?: {
                change: boolean;
                delete: boolean;
                share: boolean;
                view: boolean;
            };
            /** @description Missing with `full_perms` */
            user_can_change?: boolean;
        };
        CorrespondentRequest: {
            /** @description Old values to compare with the current values before saving */
            expected?: {
                [key: string]: unknown;
            };
            is_insensitive?: boolean;
            match?: string;
            /**
             * @description * `0`: None
             *     * `1`: Any word
             *     * `2`: All words
             *     * `3`: Exact text
             *     * `4`: Regular expression
             *     * `5`: Fuzzy
             *     * `6`: Automatic
             * @enum {integer}
             */
            matching_algorithm?: 0 | 1 | 2 | 3 | 4 | 5 | 6;
            name: string;
            owner?: number | null;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
        };
        CustomField: {
            /** @enum {string} */
            data_type: "string" | "longtext" | "url" | "date" | "boolean" | "integer" | "float" | "monetary" | "documentlink" | "select";
            /**
             * Format: int64
             * @description Missing in the answer to a creation.
             */
            document_count?: number;
            /** @description The settings of the types `select` and `monetary` */
            extra_data: components["schemas"]["CustomFieldExtraData"] | (null);
            /** Format: int64 */
            id: number;
            name: string;
        };
        /** @description The server keeps keys that it does not know. */
        CustomFieldExtraData: {
            /** @description The currency for new values of a `monetary` field */
            default_currency?: string | null;
            /** @description The choices of a `select` field */
            select_options?: components["schemas"]["CustomFieldOption"][];
        } & {
            [key: string]: unknown;
        };
        CustomFieldOption: {
            /** @description The value in the documents. The server gives an ID to a new choice. */
            id: string;
            label: string;
        } & {
            [key: string]: unknown;
        };
        CustomFieldRequest: {
            /** @enum {string} */
            data_type: "string" | "longtext" | "url" | "date" | "boolean" | "integer" | "float" | "monetary" | "documentlink" | "select";
            extra_data?: {
                [key: string]: unknown;
            } | null;
            name: string;
            /** @description Only Depaper has it. The IDs of the choices that go away on purpose. If the field has another choice that is not in `select_options`, the answer is 409 and nothing changes. */
            removed_options?: string[];
        };
        DeleteDocumentsRequest: {
            /** @description With `true`, all documents that pass the `filters` are selected, except the `excluded_documents`. Otherwise `documents` has the IDs. */
            all?: boolean;
            documents?: number[];
            excluded_documents?: number[];
            /** @description Only with `all`: the number of documents that the user has seen in the selection. If the selection has another number now, the answer is 409, and nothing changes. Only Depaper has it. */
            expected_count?: number | null;
            /** @description The parameters of the list of documents. `all` needs them, and an empty object finds all documents. With a search, send the `ordering` of the list too. Without it, or with an order by `score`, the weak documents that such a list leaves out are not selected. A list with another order shows them. */
            filters?: {
                [key: string]: unknown;
            };
            /** @description Whether a user has started this in the web interface. The record of the task shows it. */
            from_webui?: boolean;
        };
        DeleteProcessedMailsRequest: {
            mail_ids?: number[];
        };
        DeletedDocumentVersion: {
            /**
             * Format: int64
             * @description The version that everybody gets now
             */
            current_version_id: number;
            result: string;
        };
        DeletedProcessedMails: {
            /** @description The numbers of the request */
            deleted_mail_ids: number[];
            /** @description Always `OK` */
            result: string;
        };
        Document: {
            /** @description Only in a list with a search */
            __search_hit__?: components["schemas"]["SearchHit"];
            /** Format: date-time */
            added: string;
            /** Format: int64 */
            archive_serial_number: number | null;
            /** @description Null without an archive file */
            archived_file_name: string | null;
            /** @description The text of the newest version, or of the one in the parameter `version` */
            content: string;
            /** Format: int64 */
            correspondent: number | null;
            /**
             * Format: date
             * @description The date of the document
             */
            created: string;
            /**
             * Format: date
             * @deprecated
             * @description The same as `created`, for old clients
             */
            created_date: string;
            custom_fields: components["schemas"]["DocumentCustomField"][];
            /**
             * Format: date-time
             * @description Null outside of the trash
             */
            deleted_at: string | null;
            /** Format: int64 */
            document_type: number | null;
            /**
             * @description Other documents with the same file that you can see, also those in your
             *     trash. Always empty in a list.
             */
            duplicate_documents: components["schemas"]["DuplicateDocument"][];
            /** Format: int64 */
            id: number;
            /** @description Missing with `permissions` */
            is_shared_by_requester?: boolean;
            /** @description The type of the original */
            mime_type: string;
            /** Format: date-time */
            modified: string;
            /** @description The oldest one first. Empty without the permission to view notes. */
            notes: components["schemas"]["DocumentNote"][];
            /** @description The name of the file at the upload */
            original_file_name: string | null;
            owner: number | null;
            /**
             * Format: int32
             * @description Null for a file without pages
             */
            page_count: number | null;
            /** @description Only with `full_perms` */
            permissions?: {
                change: {
                    groups: number[];
                    users: number[];
                };
                view: {
                    groups: number[];
                    users: number[];
                };
            };
            /**
             * Format: int64
             * @description Null, because only main documents have an address. In the trash, a version
             *     that was deleted alone has the ID of its document here.
             */
            root_document: number | null;
            /** Format: int64 */
            storage_path: number | null;
            tags: number[];
            title: string;
            /** @description Only with the parameter `user_access`. What the user may do with this object: see it, change it, delete it, and give it another owner or share it. The rights for the kind count too. `view` is false only in the answer to a change that took the own access away. */
            user_access?: {
                change: boolean;
                delete: boolean;
                share: boolean;
                view: boolean;
            };
            /** @description Missing with `full_perms` */
            user_can_change?: boolean;
            /** @description The newest one first */
            versions: components["schemas"]["DocumentVersion"][];
        };
        /** @description How many of the selected documents have an object. */
        DocumentCount: {
            /** Format: int64 */
            document_count: number;
            /**
             * Format: int64
             * @description The ID of the object
             */
            id: number;
        };
        /** @description How many documents each list has, in the order of the request */
        DocumentCounts: {
            /**
             * @description Null if the server did not count this list: a filter is wrong, the search
             *     is not ready, or the time was over. The answer comes after about 5 seconds
             *     at the latest.
             */
            counts: (number | null)[];
        };
        DocumentCountsRequestRequest: {
            /** @description Up to 50 lists of documents. Each one is an object with the parameters of the list, as `filters` of `selection_data/` has them. With a search, send the `ordering` of the list too. */
            filters: {
                [key: string]: unknown;
            }[];
        };
        DocumentCustomField: {
            /**
             * Format: int64
             * @description The ID of the custom field
             */
            field: number;
            /** @description What a value can be. The type of the custom field decides. */
            value: (string | boolean | number | number[]) | null;
        };
        DocumentEditPdfRequest: {
            /** @description The latest file when the editor opened, even when editing an older one. Use explicit_selection. */
            current_version_id: number;
            /** @description Whether the old document goes to the trash after all new ones are there. A single new document gets its archive serial number. It has no meaning with `update_document`. */
            delete_original?: boolean;
            documents: number[];
            /** @description Whether a user has started this in the web interface. The record of the task shows it. */
            from_webui?: boolean;
            /** @description Whether a new document gets the title, the date, the correspondent, the type, the storage path, the tags, the custom fields and the permissions of the old one. `true` if it is missing. */
            include_metadata?: boolean;
            /** @description The pages of the result in their new order. A page that is not here is left out. */
            operations: {
                /** @description The new file that gets the page, from 0. Each number up to the highest one needs a page. */
                doc?: number;
                /** @description The number of the page, from 1 */
                page: number;
                /** @description A multiple of 90. The page turns to the right by it, in addition to the turn that it has. */
                rotate?: number;
            }[];
            /**
             * @description Use explicit_selection and give the ID of the file in documents.
             * @enum {string}
             */
            source_mode: "explicit_selection";
            /** @description With `true`, the result is a new version of the document. Otherwise it is a new document. */
            update_document?: boolean;
        };
        DocumentNote: {
            /** Format: date-time */
            created: string;
            /** @description `plain` or `markdown` */
            format: string;
            /** Format: int64 */
            id: number;
            note: string;
            /** @description Null if the account is gone, or if the user may not see it */
            user: components["schemas"]["DocumentNoteUser"] | (null);
        };
        DocumentNoteUser: {
            /** @description The names are missing without the permission to view users. */
            first_name?: string;
            /** Format: int64 */
            id: number;
            last_name?: string;
            username: string;
        };
        DocumentRemovePdfPasswordRequest: {
            /** @description The latest file when the editor opened, even when editing an older one. Use explicit_selection. */
            current_version_id: number;
            /** @description Whether the old document goes to the trash after all new ones are there. A single new document gets its archive serial number. It has no meaning with `update_document`. */
            delete_original?: boolean;
            documents: number[];
            /** @description Whether a user has started this in the web interface. The record of the task shows it. */
            from_webui?: boolean;
            /** @description Whether a new document gets the title, the date, the correspondent, the type, the storage path, the tags, the custom fields and the permissions of the old one. `true` if it is missing. */
            include_metadata?: boolean;
            /** @description The password that opens the files. Depaper keeps it nowhere. */
            password: string;
            /**
             * @description Use explicit_selection and give the ID of the file in documents.
             * @enum {string}
             */
            source_mode: "explicit_selection";
            /** @description With `true`, the result is a new version of the document. Otherwise it is a new document. */
            update_document?: boolean;
        };
        DocumentRequest: {
            archive_serial_number?: number | null;
            content?: string;
            correspondent: number | null;
            /** Format: date */
            created?: string;
            /** Format: date */
            created_date?: string;
            custom_fields?: {
                field: number;
                value: unknown;
            }[];
            document_type: number | null;
            /** @description Only these tags may be removed, including descendants. A further removal returns 409. */
            expected_removed_tags?: number[];
            owner?: number | null;
            remove_inbox_tags?: boolean | null;
            remove_tags?: number[] | null;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
            storage_path: number | null;
            tags: number[];
            title?: string;
        };
        DocumentSelectionRequest: {
            /** @description With `true`, all documents that pass the `filters` are selected, except the `excluded_documents`. Otherwise `documents` has the IDs. */
            all?: boolean;
            documents?: number[];
            excluded_documents?: number[];
            /** @description The parameters of the list of documents. `all` needs them, and an empty object finds all documents. With a search, send the `ordering` of the list too. Without it, or with an order by `score`, the weak documents that such a list leaves out are not selected. A list with another order shows them. */
            filters?: {
                [key: string]: unknown;
            };
        };
        DocumentType: {
            /**
             * Format: int64
             * @description Missing in the answer to a creation.
             */
            document_count?: number;
            /** Format: int64 */
            id: number;
            is_insensitive: boolean;
            match: string;
            /** Format: int32 */
            matching_algorithm: number;
            name: string;
            owner: number | null;
            /** @description Only with `full_perms` */
            permissions?: {
                change: {
                    groups: number[];
                    users: number[];
                };
                view: {
                    groups: number[];
                    users: number[];
                };
            };
            slug: string;
            /** @description Only with the parameter `user_access`. What the user may do with this object: see it, change it, delete it, and give it another owner or share it. The rights for the kind count too. `view` is false only in the answer to a change that took the own access away. */
            user_access?: {
                change: boolean;
                delete: boolean;
                share: boolean;
                view: boolean;
            };
            /** @description Missing with `full_perms` */
            user_can_change?: boolean;
        };
        DocumentTypeRequest: {
            /** @description Old values to compare with the current values before saving */
            expected?: {
                [key: string]: unknown;
            };
            is_insensitive?: boolean;
            match?: string;
            /**
             * @description * `0`: None
             *     * `1`: Any word
             *     * `2`: All words
             *     * `3`: Exact text
             *     * `4`: Regular expression
             *     * `5`: Fuzzy
             *     * `6`: Automatic
             * @enum {integer}
             */
            matching_algorithm?: 0 | 1 | 2 | 3 | 4 | 5 | 6;
            name: string;
            owner?: number | null;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
        };
        DocumentVersion: {
            /** Format: date-time */
            added: string;
            /** @description SHA-256 of the original */
            checksum: string;
            /**
             * @description Whether clients get the archive file of this version. Only Depaper has
             *     it.
             */
            has_archive_version: boolean;
            /** Format: int64 */
            id: number;
            /** @description Whether it is the first file. It has the ID of the document. */
            is_root: boolean;
            /**
             * @description The type of the original. The one of the document belongs to the first
             *     file. Only Depaper has it.
             */
            mime_type: string;
            /**
             * Format: int32
             * @description Null for the first file
             */
            version_index: number | null;
            version_label: string | null;
        };
        DocumentVersionRequest: {
            /** Format: binary */
            document: string;
            file_size?: number | null;
            version_label?: string;
        };
        DuplicateDocument: {
            /** Format: date-time */
            deleted_at: string | null;
            /** Format: int64 */
            id: number;
            title: string;
        };
        DuplicateOfTask: {
            /** Format: date-time */
            deleted_at: string | null;
            /** Format: int64 */
            id: number;
            title: string;
        };
        EditPdfRequest: {
            /** @description Whether the old document goes to the trash after all new ones are there. A single new document gets its archive serial number. It has no meaning with `update_document`. */
            delete_original?: boolean;
            documents: number[];
            /** @description Whether a user has started this in the web interface. The record of the task shows it. */
            from_webui?: boolean;
            /** @description Whether a new document gets the title, the date, the correspondent, the type, the storage path, the tags, the custom fields and the permissions of the old one. `true` if it is missing. */
            include_metadata?: boolean;
            /** @description The pages of the result in their new order. A page that is not here is left out. */
            operations: {
                /** @description The new file that gets the page, from 0. Each number up to the highest one needs a page. */
                doc?: number;
                /** @description The number of the page, from 1 */
                page: number;
                /** @description A multiple of 90. The page turns to the right by it, in addition to the turn that it has. */
                rotate?: number;
            }[];
            /**
             * @description Which file is read. `latest_version`: the newest one of the document. `explicit_selection`: exactly the one with this ID. It can be the ID of an older version, and the ID of a document is also the one of its first file. `latest_version` if it is missing.
             * @enum {string}
             */
            source_mode?: "latest_version" | "explicit_selection";
            /** @description With `true`, the result is a new version of the document. Otherwise it is a new document. */
            update_document?: boolean;
        };
        EmailDocumentRequest: {
            /** @description The mail addresses of all recipients, 50 at most, with commas between them. Everybody gets the same mail and sees the others */
            addresses: string;
            message: string;
            subject: string;
            /** @description Attaches the archive files. A document without one sends its original. The default is `true` */
            use_archive_version?: boolean;
        };
        EmailDocumentsRequest: {
            /** @description The mail addresses of all recipients, 50 at most, with commas between them. Everybody gets the same mail and sees the others */
            addresses: string;
            documents: number[];
            message: string;
            subject: string;
            /** @description Attaches the archive files. A document without one sends its original. The default is `true` */
            use_archive_version?: boolean;
        };
        EmailSent: {
            /** @description A sentence for the user */
            message: string;
        };
        FileProperty: {
            key: string;
            namespace: string;
            prefix: string;
            value: string;
        };
        FileTypeCount: {
            mime_type: string;
            /** Format: uint64 */
            mime_type_count: number;
        };
        GlobalSearch: {
            correspondents: components["schemas"]["Correspondent"][];
            custom_fields: components["schemas"]["CustomField"][];
            document_types: components["schemas"]["DocumentType"][];
            documents: components["schemas"]["SearchDocument"][];
            groups: components["schemas"]["Group"][];
            mail_accounts: components["schemas"]["MailAccount"][];
            mail_rules: components["schemas"]["MailRule"][];
            saved_views: components["schemas"]["SavedView"][];
            storage_paths: components["schemas"]["StoragePath"][];
            tags: components["schemas"]["Tag"][];
            /** Format: uint */
            total: number;
            users: components["schemas"]["User"][];
            workflows: components["schemas"]["Workflow"][];
        };
        Group: {
            /** Format: int64 */
            id: number;
            name: string;
            /** @description Codes such as `view_document` */
            permissions: string[];
        };
        GroupRequest: {
            name: string;
            permissions: string[];
        };
        /** @description An identity provider that the user can link. */
        IdentityProvider: {
            /** @description Begins the link */
            login_url: string;
            name: string;
        };
        LinkedAccount: {
            /** Format: int64 */
            id: number;
            /** @description What the person is called there */
            name: string;
            /** @description The name of the provider in the settings */
            provider: string;
        };
        LinkedAccountIdRequest: {
            id: number;
        };
        LogEntry: {
            /** @description `create` or `update` */
            action: string;
            /** @description Null for a change by the server, or if the account is gone */
            actor: components["schemas"]["LogEntryActor"] | (null);
            /**
             * @description The name of each changed field. Usually, it has a list with the old and the
             *     new value. For tags and custom fields it is an object with a `type`. In
             *     `objects` are the names of the tags that you can see now, and `hidden` is
             *     the number of the others. Only Depaper has `hidden`.
             */
            changes: {
                [key: string]: unknown;
            };
            /** Format: int64 */
            id: number;
            /** Format: date-time */
            timestamp: string;
        };
        LogEntryActor: {
            /** Format: int64 */
            id: number;
            /** @description Empty without the permission to view users, except for your own changes */
            username: string;
        };
        MailAccount: {
            /**
             * Format: int32
             * @description 1 IMAP, 2 Gmail, 3 Outlook
             */
            account_type: number;
            character_set: string;
            /** @description When the access token ends */
            expiration: string | null;
            /** Format: int64 */
            id: number;
            /**
             * Format: int32
             * @description Only an account of an old installation can lack it.
             */
            imap_port: number | null;
            /**
             * Format: int32
             * @description 1 no encryption, 2 TLS from the start, 3 STARTTLS
             */
            imap_security: number;
            imap_server: string;
            /** @description Whether the password is an access token */
            is_token: boolean;
            name: string;
            owner: number | null;
            /**
             * @description Always the same ten asterisks. A client can send them back, and the stored
             *     password stays.
             */
            password: string;
            /** @description Only with `full_perms` */
            permissions?: {
                change: {
                    groups: number[];
                    users: number[];
                };
                view: {
                    groups: number[];
                    users: number[];
                };
            };
            /** @description Only with the parameter `user_access`. What the user may do with this object: see it, change it, delete it, and give it another owner or share it. The rights for the kind count too. `view` is false only in the answer to a change that took the own access away. */
            user_access?: {
                change: boolean;
                delete: boolean;
                share: boolean;
                view: boolean;
            };
            /** @description Missing with `full_perms` */
            user_can_change?: boolean;
            username: string;
        };
        MailAccountRequest: {
            /**
             * @description * `1`: IMAP
             *     * `2`: Gmail
             *     * `3`: Outlook
             * @enum {integer}
             */
            account_type?: 1 | 2 | 3;
            character_set?: string;
            /** Format: date-time */
            expiration?: string | null;
            imap_port: number;
            /**
             * @description * `1`: None
             *     * `2`: TLS
             *     * `3`: STARTTLS
             * @enum {integer}
             */
            imap_security?: 1 | 2 | 3;
            imap_server: string;
            is_token?: boolean;
            name: string;
            owner?: number | null;
            /** @description The password or the access token. With nothing but asterisks, the stored one stays. It is needed again after a change of `imap_server`, `imap_port` or `imap_security`. */
            password: string;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
            username: string;
        };
        MailAccountTestRequest: {
            /**
             * @description * `1`: IMAP
             *     * `2`: Gmail
             *     * `3`: Outlook
             * @enum {integer}
             */
            account_type?: 1 | 2 | 3;
            character_set?: string;
            /** Format: date-time */
            expiration?: string | null;
            /** @description The ID of an existing account. Its password counts if this one has nothing but asterisks. */
            id?: number | null;
            imap_port: number;
            /**
             * @description * `1`: None
             *     * `2`: TLS
             *     * `3`: STARTTLS
             * @enum {integer}
             */
            imap_security?: 1 | 2 | 3;
            imap_server: string;
            is_token?: boolean;
            name?: string | null;
            /** @description The password or the access token. With nothing but asterisks, the stored one stays. It is needed again after a change of `imap_server`, `imap_port` or `imap_security`. */
            password: string;
            username: string;
        };
        MailAccountTestResult: {
            success: boolean;
        };
        MailRule: {
            /**
             * Format: int64
             * @description The ID of the mail account
             */
            account: number;
            /**
             * Format: int32
             * @description 1 delete, 2 move to a folder, 3 mark as read, 4 flag, 5 add a keyword
             */
            action: number;
            /** @description The folder or the keyword for the actions 2 and 5 */
            action_parameter: string | null;
            /** Format: int64 */
            assign_correspondent: number | null;
            /**
             * Format: int32
             * @description 1 nothing, 2 the address of the sender, 3 the name of the sender, 4 the
             *     one in `assign_correspondent`
             */
            assign_correspondent_from: number;
            /** Format: int64 */
            assign_document_type: number | null;
            /** @description Whether the documents get the owner of the rule */
            assign_owner_from_rule: boolean;
            /** @description The IDs of tags */
            assign_tags: number[];
            /**
             * Format: int32
             * @description 1 the subject, 2 the name of the file, 3 nothing
             */
            assign_title_from: number;
            /**
             * Format: int32
             * @description 1 attachments, 2 also files that are embedded in the text
             */
            attachment_type: number;
            /**
             * Format: int32
             * @description 1 the attachments, 2 the whole mail, 3 both
             */
            consumption_scope: number;
            enabled: boolean;
            filter_attachment_filename_exclude: string | null;
            /** @description Patterns with `*` and `?`, separated by commas */
            filter_attachment_filename_include: string | null;
            filter_body: string | null;
            filter_from: string | null;
            filter_subject: string | null;
            filter_to: string | null;
            folder: string;
            /** Format: int64 */
            id: number;
            /**
             * Format: int32
             * @description Days. 0 stands for no limit.
             */
            maximum_age: number;
            name: string;
            /**
             * Format: int32
             * @description The rules of an account run in the order of this number.
             */
            order: number;
            owner: number | null;
            /**
             * Format: int32
             * @description 0 the setting of the installation, 1 text and then HTML, 2 HTML and then
             *     text, 3 only HTML, 4 only text
             */
            pdf_layout: number;
            /** @description Only with `full_perms` */
            permissions?: {
                change: {
                    groups: number[];
                    users: number[];
                };
                view: {
                    groups: number[];
                    users: number[];
                };
            };
            /** @description Whether the other rules do not run after this one has found something */
            stop_processing: boolean;
            /** @description Only with the parameter `user_access`. What the user may do with this object: see it, change it, delete it, and give it another owner or share it. The rights for the kind count too. `view` is false only in the answer to a change that took the own access away. */
            user_access?: {
                change: boolean;
                delete: boolean;
                share: boolean;
                view: boolean;
            };
            /** @description Missing with `full_perms` */
            user_can_change?: boolean;
        };
        MailRuleRequest: {
            account: number;
            /**
             * @description * `1`: Delete
             *     * `2`: Move to a folder
             *     * `3`: Mark as read
             *     * `4`: Flag
             *     * `5`: Add a keyword
             * @enum {integer}
             */
            action?: 1 | 2 | 3 | 4 | 5;
            /** @description The folder or the keyword. A request that sets `action` to 2 or 5 must have it. A keyword such as `apple:green` stands for a color of Apple Mail. */
            action_parameter?: string | null;
            assign_correspondent?: number | null;
            /**
             * @description * `1`: None
             *     * `2`: Address of the sender
             *     * `3`: Name of the sender
             *     * `4`: The one in assign_correspondent
             * @enum {integer}
             */
            assign_correspondent_from?: 1 | 2 | 3 | 4;
            assign_document_type?: number | null;
            assign_owner_from_rule?: boolean;
            assign_tags?: number[];
            /**
             * @description * `1`: Subject
             *     * `2`: Name of the file
             *     * `3`: None
             * @enum {integer}
             */
            assign_title_from?: 1 | 2 | 3;
            /**
             * @description * `1`: Attachments
             *     * `2`: Attachments and embedded files
             * @enum {integer}
             */
            attachment_type?: 1 | 2;
            /**
             * @description * `1`: Attachments
             *     * `2`: Mail
             *     * `3`: Mail and attachments
             * @enum {integer}
             */
            consumption_scope?: 1 | 2 | 3;
            enabled?: boolean;
            filter_attachment_filename_exclude?: string | null;
            filter_attachment_filename_include?: string | null;
            filter_body?: string | null;
            filter_from?: string | null;
            filter_subject?: string | null;
            filter_to?: string | null;
            folder?: string;
            maximum_age?: number;
            name: string;
            order?: number;
            owner?: number | null;
            /**
             * @description * `0`: Setting of the installation
             *     * `1`: Text, then HTML
             *     * `2`: HTML, then text
             *     * `3`: HTML
             *     * `4`: Text
             * @enum {integer}
             */
            pdf_layout?: 0 | 1 | 2 | 3 | 4;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
            stop_processing?: boolean;
        };
        MergeDocumentsAsVersionsRequest: {
            documents: number[];
            /** @description Whether a user has started this in the web interface. The record of the task shows it. */
            from_webui?: boolean;
            /** @description The one of `documents` that stays, with all its values. The others become versions of it, in the order of the list. */
            root_document_id: number;
            /** @description Only if exactly one document becomes a version */
            version_label?: string;
        };
        MergeDocumentsRequest: {
            /** @description Whether a document whose original is no PDF is there with its archive file. Otherwise it is left out. */
            archive_fallback?: boolean;
            /** @description Whether the documents whose pages are in the new one go to the trash after it is there. The new one gets an archive serial number of them then: the one of `metadata_document_id`, or else the first. */
            delete_originals?: boolean;
            documents: number[];
            /** @description Whether a user has started this in the web interface. The record of the task shows it. */
            from_webui?: boolean;
            /** @description The document that gives its values to the new one. It is one of `documents`. The title gets the addition ` (merged)`. */
            metadata_document_id?: number | null;
            /**
             * @description Which file is read. `latest_version`: the newest one of the document. `explicit_selection`: exactly the one with this ID. It can be the ID of an older version, and the ID of a document is also the one of its first file. `latest_version` if it is missing.
             * @enum {string}
             */
            source_mode?: "latest_version" | "explicit_selection";
        };
        Metadata: {
            archive_checksum: string | null;
            /** @description The path below the folder of the archive files, for the same users */
            archive_media_filename: string | null;
            archive_metadata: components["schemas"]["FileProperty"][] | null;
            /** Format: uint64 */
            archive_size: number | null;
            barcodes: components["schemas"]["Barcode"][];
            has_archive_version: boolean;
            /** @description The language of the text in two letters */
            lang: string;
            /**
             * @description The path below the folder of the originals. Only the owner of the document
             *     and superusers see it, because it can have the name of a label or a title
             *     that the document had before. For everybody else it is empty.
             */
            media_filename: string;
            /** @description SHA-256 of the original */
            original_checksum: string;
            /** @description The name of the file at the upload */
            original_filename: string | null;
            /** @description The properties inside a PDF or an office file. Null without the file. */
            original_metadata: components["schemas"]["FileProperty"][] | null;
            original_mime_type: string;
            /**
             * Format: uint64
             * @description In bytes. Null if the file is not at its place.
             */
            original_size: number | null;
        };
        Myself: {
            /** @description It is missing if the user has none. */
            first_name?: string;
            /** @description IDs of groups */
            groups: number[];
            /** Format: int64 */
            id: number;
            is_staff: boolean;
            is_superuser: boolean;
            /** @description It is missing if the user has none. */
            last_name?: string;
            username: string;
        };
        /** @description It has no `Debug`, because a secret must not get into a log. */
        NewAuthenticatorApp: {
            /** @description The address as a QR code, a complete SVG document */
            qr_svg: string;
            /** @description The secret for an app without a camera, in base 32 */
            secret: string;
            /** @description The secret as an address that an app understands */
            url: string;
        };
        NoteCreateRequest: {
            /** @enum {string} */
            format?: "plain" | "markdown";
            note: string;
        };
        NothingRequest: Record<string, never>;
        OcrTemplate: {
            /** @description Format strings by target name or custom field ID. */
            combine_formats: {
                [key: string]: unknown;
            };
            /** Format: date-time */
            created: string;
            enabled: boolean;
            /** Format: int64 */
            id: number;
            is_insensitive: boolean;
            match: string;
            /** Format: int32 */
            matching_algorithm: number;
            name: string;
            owner: number | null;
            /** @description Only with `full_perms` */
            permissions?: {
                change: {
                    groups: number[];
                    users: number[];
                };
                view: {
                    groups: number[];
                    users: number[];
                };
            };
            /** Format: int64 */
            sample_document: number | null;
            /** Format: int32 */
            source_height: number;
            /** Format: int32 */
            source_width: number;
            /** Format: date-time */
            updated: string;
            /** @description Only with the parameter `user_access`. What the user may do with this object: see it, change it, delete it, and give it another owner or share it. The rights for the kind count too. `view` is false only in the answer to a change that took the own access away. */
            user_access?: {
                change: boolean;
                delete: boolean;
                share: boolean;
                view: boolean;
            };
            /** @description Missing with `full_perms` */
            user_can_change?: boolean;
            zones: components["schemas"]["OcrZone"][];
        };
        OcrTemplateRequest: {
            combine_formats?: {
                [key: string]: unknown;
            };
            enabled?: boolean;
            /** @description Old values to compare with the current values before saving */
            expected?: {
                [key: string]: unknown;
            };
            is_insensitive?: boolean;
            match?: string;
            /**
             * @description * `0`: None
             *     * `1`: Any word
             *     * `2`: All words
             *     * `3`: Exact text
             *     * `4`: Regular expression
             *     * `5`: Fuzzy
             * @enum {integer}
             */
            matching_algorithm?: 0 | 1 | 2 | 3 | 4 | 5;
            name: string;
            owner?: number | null;
            sample_document?: number | null;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
            source_height: number;
            source_width: number;
            /** @description Replaces every zone. Leave this out to keep the zones and their IDs. */
            zones?: {
                custom_field?: number | null;
                date_format?: string;
                height: number;
                name: string;
                ocr_language?: string;
                order?: number;
                page?: number | null;
                /** @enum {string} */
                target?: "custom_field" | "title" | "asn" | "created";
                /** @enum {string} */
                transform?: "none" | "strip" | "uppercase" | "lowercase" | "numeric" | "strip_punctuation" | "date" | "qr_code";
                validation_regex?: string;
                width: number;
                x: number;
                y: number;
                zone_source_height?: number | null;
                zone_source_width?: number | null;
            }[];
        };
        OcrZone: {
            /** Format: int64 */
            custom_field: number | null;
            date_format: string;
            /** Format: int32 */
            height: number;
            /** Format: int64 */
            id: number;
            name: string;
            ocr_language: string;
            /** Format: int32 */
            order: number;
            /**
             * Format: int32
             * @description Null and 1 mean the first page, -1 means the last.
             */
            page: number | null;
            /** @enum {string} */
            target: "custom_field" | "title" | "asn" | "created";
            /** @enum {string} */
            transform: "none" | "strip" | "uppercase" | "lowercase" | "numeric" | "strip_punctuation" | "date" | "qr_code";
            validation_regex: string;
            /** Format: int32 */
            width: number;
            /** Format: int32 */
            x: number;
            /** Format: int32 */
            y: number;
            /** Format: int32 */
            zone_source_height: number | null;
            /** Format: int32 */
            zone_source_width: number | null;
        };
        OcrZoneTestRequest: {
            document: number;
            zone: {
                custom_field?: number | null;
                date_format?: string;
                height: number;
                name?: string;
                ocr_language?: string;
                order?: number;
                page?: number | null;
                /** @enum {string} */
                target?: "custom_field" | "title" | "asn" | "created";
                /** @enum {string} */
                transform?: "none" | "strip" | "uppercase" | "lowercase" | "numeric" | "strip_punctuation" | "date" | "qr_code";
                validation_regex?: string;
                width: number;
                x?: number;
                y?: number;
                zone_source_height?: number | null;
                zone_source_width?: number | null;
            };
        };
        OcrZoneTestResult: {
            raw_text: string | null;
            regex: string;
            /** @description Absent text or an empty expression gives null. */
            regex_match: boolean | null;
            /** @description The transformed text, even if the expression rejects it. */
            value: string | null;
        };
        PaginatedCorrespondentList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["Correspondent"][];
        };
        PaginatedCustomFieldList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["CustomField"][];
        };
        PaginatedDocumentList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            /** @description Always null. Only with a search. */
            corrected_query?: string | null;
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["Document"][];
            /** @description What the search can miss, because the index is not complete yet. Usually missing. */
            search_warning?: string;
            selection_data?: components["schemas"]["SelectionData"];
        };
        PaginatedDocumentTypeList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["DocumentType"][];
        };
        PaginatedGroupList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["Group"][];
        };
        PaginatedMailAccountList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["MailAccount"][];
        };
        PaginatedMailRuleList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["MailRule"][];
        };
        PaginatedOcrTemplateList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["OcrTemplate"][];
        };
        PaginatedProcessedMailList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["ProcessedMail"][];
        };
        PaginatedSavedViewList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["SavedView"][];
        };
        PaginatedShareLinkBundleList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["ShareLinkBundle"][];
        };
        PaginatedShareLinkList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["ShareLink"][];
        };
        PaginatedStoragePathList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["StoragePath"][];
        };
        PaginatedTagList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** @description The objects of all pages with everything below them */
            display_count?: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["Tag"][];
        };
        PaginatedTaskList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["Task"][];
        };
        PaginatedUserList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["User"][];
        };
        PaginatedWorkflowActionList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["WorkflowAction"][];
        };
        PaginatedWorkflowList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["Workflow"][];
        };
        PaginatedWorkflowTriggerList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["WorkflowTrigger"][];
        };
        PatchedApplicationConfigurationRequest: {
            ai_enabled?: boolean | null;
            /** Format: binary */
            app_logo?: string | null;
            app_title?: string | null;
            /** @enum {string|null} */
            archive_file_generation?: "auto" | "always" | "never" | null;
            barcode_asn_prefix?: string | null;
            barcode_dpi?: number | null;
            barcode_enable_asn?: boolean | null;
            barcode_enable_tag?: boolean | null;
            barcode_enable_tiff_support?: boolean | null;
            barcode_max_pages?: number | null;
            barcode_retain_split_pages?: boolean | null;
            barcode_store_values?: boolean | null;
            barcode_string?: string | null;
            barcode_tag_mapping?: string | null;
            barcode_tag_split?: boolean | null;
            barcode_upscale?: number | null;
            barcodes_enabled?: boolean | null;
            /** @enum {string|null} */
            color_conversion_strategy?: "LeaveColorUnchanged" | "RGB" | "UseDeviceIndependentColor" | "Gray" | "CMYK" | null;
            deskew?: boolean | null;
            image_dpi?: number | null;
            language?: string | null;
            llm_api_key?: string | null;
            /** @enum {string|null} */
            llm_backend?: "openai-like" | "ollama" | null;
            llm_context_size?: number | null;
            llm_embedding_api_key?: string | null;
            /** @enum {string|null} */
            llm_embedding_backend?: "openai-like" | "huggingface" | "ollama" | null;
            llm_embedding_chunk_size?: number | null;
            llm_embedding_endpoint?: string | null;
            llm_embedding_model?: string | null;
            llm_endpoint?: string | null;
            llm_model?: string | null;
            llm_output_language?: string | null;
            llm_request_timeout?: number | null;
            max_image_pixels?: number | null;
            /** @enum {string|null} */
            mode?: "auto" | "force" | "redo" | "off" | null;
            /** @enum {string|null} */
            output_type?: "pdf" | "pdfa" | "pdfa-1" | "pdfa-2" | "pdfa-3" | null;
            pages?: number | null;
            remote_ocr_api_key?: string | null;
            remote_ocr_endpoint?: string | null;
            /** @enum {string|null} */
            remote_ocr_engine?: "azureai" | null;
            /** @enum {string|null} */
            remote_ocr_mode?: "always" | "workflow_only" | null;
            rotate_pages?: boolean | null;
            rotate_pages_threshold?: number | null;
            /** @enum {string|null} */
            unpaper_clean?: "clean" | "clean-final" | "none" | null;
            user_args?: string | null;
        };
        PatchedCorrespondentRequest: {
            /** @description Old values to compare with the current values before saving */
            expected?: {
                [key: string]: unknown;
            };
            is_insensitive?: boolean;
            match?: string;
            /**
             * @description * `0`: None
             *     * `1`: Any word
             *     * `2`: All words
             *     * `3`: Exact text
             *     * `4`: Regular expression
             *     * `5`: Fuzzy
             *     * `6`: Automatic
             * @enum {integer}
             */
            matching_algorithm?: 0 | 1 | 2 | 3 | 4 | 5 | 6;
            name?: string;
            owner?: number | null;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
        };
        PatchedCustomFieldRequest: {
            /** @enum {string} */
            data_type?: "string" | "longtext" | "url" | "date" | "boolean" | "integer" | "float" | "monetary" | "documentlink" | "select";
            extra_data?: {
                [key: string]: unknown;
            } | null;
            name?: string;
            /** @description Only Depaper has it. The IDs of the choices that go away on purpose. If the field has another choice that is not in `select_options`, the answer is 409 and nothing changes. */
            removed_options?: string[];
        };
        PatchedDocumentRequest: {
            archive_serial_number?: number | null;
            content?: string;
            correspondent?: number | null;
            /** Format: date */
            created?: string;
            /** Format: date */
            created_date?: string;
            custom_fields?: {
                field: number;
                value: unknown;
            }[];
            document_type?: number | null;
            /** @description Only these tags may be removed, including descendants. A further removal returns 409. */
            expected_removed_tags?: number[];
            owner?: number | null;
            remove_inbox_tags?: boolean | null;
            remove_tags?: number[] | null;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
            storage_path?: number | null;
            tags?: number[];
            title?: string;
        };
        PatchedDocumentTypeRequest: {
            /** @description Old values to compare with the current values before saving */
            expected?: {
                [key: string]: unknown;
            };
            is_insensitive?: boolean;
            match?: string;
            /**
             * @description * `0`: None
             *     * `1`: Any word
             *     * `2`: All words
             *     * `3`: Exact text
             *     * `4`: Regular expression
             *     * `5`: Fuzzy
             *     * `6`: Automatic
             * @enum {integer}
             */
            matching_algorithm?: 0 | 1 | 2 | 3 | 4 | 5 | 6;
            name?: string;
            owner?: number | null;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
        };
        PatchedDocumentVersionLabelRequest: {
            /** @description Required. Null and an empty text remove the label. */
            version_label?: string | null;
        };
        PatchedGroupRequest: {
            name?: string;
            permissions?: string[];
        };
        PatchedMailAccountRequest: {
            /**
             * @description * `1`: IMAP
             *     * `2`: Gmail
             *     * `3`: Outlook
             * @enum {integer}
             */
            account_type?: 1 | 2 | 3;
            character_set?: string;
            /** Format: date-time */
            expiration?: string | null;
            imap_port?: number;
            /**
             * @description * `1`: None
             *     * `2`: TLS
             *     * `3`: STARTTLS
             * @enum {integer}
             */
            imap_security?: 1 | 2 | 3;
            imap_server?: string;
            is_token?: boolean;
            name?: string;
            owner?: number | null;
            /** @description The password or the access token. With nothing but asterisks, the stored one stays. It is needed again after a change of `imap_server`, `imap_port` or `imap_security`. */
            password?: string;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
            username?: string;
        };
        PatchedMailRuleRequest: {
            account?: number;
            /**
             * @description * `1`: Delete
             *     * `2`: Move to a folder
             *     * `3`: Mark as read
             *     * `4`: Flag
             *     * `5`: Add a keyword
             * @enum {integer}
             */
            action?: 1 | 2 | 3 | 4 | 5;
            /** @description The folder or the keyword. A request that sets `action` to 2 or 5 must have it. A keyword such as `apple:green` stands for a color of Apple Mail. */
            action_parameter?: string | null;
            assign_correspondent?: number | null;
            /**
             * @description * `1`: None
             *     * `2`: Address of the sender
             *     * `3`: Name of the sender
             *     * `4`: The one in assign_correspondent
             * @enum {integer}
             */
            assign_correspondent_from?: 1 | 2 | 3 | 4;
            assign_document_type?: number | null;
            assign_owner_from_rule?: boolean;
            assign_tags?: number[];
            /**
             * @description * `1`: Subject
             *     * `2`: Name of the file
             *     * `3`: None
             * @enum {integer}
             */
            assign_title_from?: 1 | 2 | 3;
            /**
             * @description * `1`: Attachments
             *     * `2`: Attachments and embedded files
             * @enum {integer}
             */
            attachment_type?: 1 | 2;
            /**
             * @description * `1`: Attachments
             *     * `2`: Mail
             *     * `3`: Mail and attachments
             * @enum {integer}
             */
            consumption_scope?: 1 | 2 | 3;
            enabled?: boolean;
            filter_attachment_filename_exclude?: string | null;
            filter_attachment_filename_include?: string | null;
            filter_body?: string | null;
            filter_from?: string | null;
            filter_subject?: string | null;
            filter_to?: string | null;
            folder?: string;
            maximum_age?: number;
            name?: string;
            order?: number;
            owner?: number | null;
            /**
             * @description * `0`: Setting of the installation
             *     * `1`: Text, then HTML
             *     * `2`: HTML, then text
             *     * `3`: HTML
             *     * `4`: Text
             * @enum {integer}
             */
            pdf_layout?: 0 | 1 | 2 | 3 | 4;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
            stop_processing?: boolean;
        };
        PatchedOcrTemplateRequest: {
            combine_formats?: {
                [key: string]: unknown;
            };
            enabled?: boolean;
            /** @description Old values to compare with the current values before saving */
            expected?: {
                [key: string]: unknown;
            };
            is_insensitive?: boolean;
            match?: string;
            /**
             * @description * `0`: None
             *     * `1`: Any word
             *     * `2`: All words
             *     * `3`: Exact text
             *     * `4`: Regular expression
             *     * `5`: Fuzzy
             * @enum {integer}
             */
            matching_algorithm?: 0 | 1 | 2 | 3 | 4 | 5;
            name?: string;
            owner?: number | null;
            sample_document?: number | null;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
            source_height?: number;
            source_width?: number;
            /** @description Replaces every zone. Leave this out to keep the zones and their IDs. */
            zones?: {
                custom_field?: number | null;
                date_format?: string;
                height: number;
                name: string;
                ocr_language?: string;
                order?: number;
                page?: number | null;
                /** @enum {string} */
                target?: "custom_field" | "title" | "asn" | "created";
                /** @enum {string} */
                transform?: "none" | "strip" | "uppercase" | "lowercase" | "numeric" | "strip_punctuation" | "date" | "qr_code";
                validation_regex?: string;
                width: number;
                x: number;
                y: number;
                zone_source_height?: number | null;
                zone_source_width?: number | null;
            }[];
        };
        PatchedProfileInputRequest: {
            email?: string;
            first_name?: string;
            last_name?: string;
            password?: string;
        };
        PatchedSavedViewRequest: {
            /** @description Names of columns, for example `title` and `custom_field_3` */
            display_fields?: string[] | null;
            /** @enum {string|null} */
            display_mode?: "table" | "smallCards" | "largeCards" | null;
            filter_rules?: {
                /**
                 * @description * `0`: title_search
                 *     * `1`: content__icontains
                 *     * `2`: archive_serial_number
                 *     * `3`: correspondent__id
                 *     * `4`: document_type__id
                 *     * `5`: is_in_inbox
                 *     * `6`: tags__id__all
                 *     * `7`: is_tagged
                 *     * `8`: created__date__lt
                 *     * `9`: created__date__gt
                 *     * `10`: created__year
                 *     * `11`: created__month
                 *     * `12`: created__day
                 *     * `13`: added__date__lt
                 *     * `14`: added__date__gt
                 *     * `15`: modified__date__lt
                 *     * `16`: modified__date__gt
                 *     * `17`: tags__id__none
                 *     * `18`: archive_serial_number__isnull
                 *     * `19`: text
                 *     * `20`: query
                 *     * `21`: more_like_id
                 *     * `22`: tags__id__in
                 *     * `23`: archive_serial_number__gt
                 *     * `24`: archive_serial_number__lt
                 *     * `25`: storage_path__id
                 *     * `26`: correspondent__id__in
                 *     * `27`: correspondent__id__none
                 *     * `28`: document_type__id__in
                 *     * `29`: document_type__id__none
                 *     * `30`: storage_path__id__in
                 *     * `31`: storage_path__id__none
                 *     * `32`: owner__id
                 *     * `33`: owner__id__in
                 *     * `34`: owner__isnull
                 *     * `35`: owner__id__none
                 *     * `36`: custom_fields__icontains
                 *     * `37`: shared_by__id
                 *     * `38`: custom_fields__id__all
                 *     * `39`: custom_fields__id__in
                 *     * `40`: custom_fields__id__none
                 *     * `41`: has_custom_fields
                 *     * `42`: custom_field_query
                 *     * `43`: created__date__lte
                 *     * `44`: created__date__gte
                 *     * `45`: added__date__lte
                 *     * `46`: added__date__gte
                 *     * `47`: mime_type
                 *     * `48`: title_search
                 *     * `49`: text
                 *     * `50`: has_duplicates
                 * @enum {integer}
                 */
                rule_type: 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20 | 21 | 22 | 23 | 24 | 25 | 26 | 27 | 28 | 29 | 30 | 31 | 32 | 33 | 34 | 35 | 36 | 37 | 38 | 39 | 40 | 41 | 42 | 43 | 44 | 45 | 46 | 47 | 48 | 49 | 50;
                value?: string | null;
            }[];
            /** @enum {string} */
            icon?: "archive" | "bank" | "basket" | "bell" | "bookmark" | "boxes" | "briefcase" | "building" | "calculator" | "calendar" | "camera" | "card-checklist" | "cash" | "chat-left-text" | "check-circle" | "clipboard" | "clock-history" | "credit-card" | "download" | "envelope" | "exclamation-triangle" | "file-earmark" | "file-earmark-check" | "file-earmark-lock" | "file-earmark-medical" | "file-earmark-person" | "file-earmark-spreadsheet" | "file-text" | "files" | "folder" | "funnel" | "gear" | "globe2" | "hash" | "heart" | "house" | "inbox" | "journals" | "list-task" | "newspaper" | "paperclip" | "people" | "person" | "printer" | "receipt" | "safe" | "search" | "send" | "shop" | "stack" | "stars" | "tag" | "tags" | "telephone" | "truck" | "upc-scan" | "wallet2";
            name?: string;
            owner?: number | null;
            page_size?: number | null;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
            /** @description Only in version 9, and only for the user who asks */
            show_in_sidebar?: boolean;
            /** @description Only in version 9, and only for the user who asks */
            show_on_dashboard?: boolean;
            /** @description A value of `ordering` in the document list, without a minus */
            sort_field?: string | null;
            sort_reverse?: boolean;
        };
        PatchedStoragePathRequest: {
            is_insensitive?: boolean;
            match?: string;
            /**
             * @description * `0`: None
             *     * `1`: Any word
             *     * `2`: All words
             *     * `3`: Exact text
             *     * `4`: Regular expression
             *     * `5`: Fuzzy
             *     * `6`: Automatic
             * @enum {integer}
             */
            matching_algorithm?: 0 | 1 | 2 | 3 | 4 | 5 | 6;
            name?: string;
            owner?: number | null;
            /** @description The template of the file name, below the folder of the documents. */
            path?: string;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
        };
        PatchedTagRequest: {
            color?: string;
            /** @description Old values to compare with the current values before saving */
            expected?: {
                [key: string]: unknown;
            };
            is_inbox_tag?: boolean;
            is_insensitive?: boolean;
            match?: string;
            /**
             * @description * `0`: None
             *     * `1`: Any word
             *     * `2`: All words
             *     * `3`: Exact text
             *     * `4`: Regular expression
             *     * `5`: Fuzzy
             *     * `6`: Automatic
             * @enum {integer}
             */
            matching_algorithm?: 0 | 1 | 2 | 3 | 4 | 5 | 6;
            name?: string;
            owner?: number | null;
            parent?: number | null;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
        };
        PatchedUserRequest: {
            /** Format: date-time */
            date_joined?: string;
            email?: string;
            first_name?: string;
            groups?: number[];
            is_active?: boolean;
            is_staff?: boolean;
            is_superuser?: boolean;
            last_name?: string;
            password?: string;
            user_permissions?: string[];
            username?: string;
        };
        PatchedWorkflowActionRequest: {
            ai_create_missing?: boolean;
            ai_overwrite_existing?: boolean;
            /** @description A list of names, such as `title` and `tags` */
            ai_suggestion_fields?: unknown;
            assign_change_groups?: number[];
            assign_change_users?: number[];
            assign_correspondent?: number | null;
            assign_custom_fields?: number[];
            /** @description An object. The ID of a custom field is the name of its value. */
            assign_custom_fields_values?: unknown;
            assign_document_type?: number | null;
            assign_owner?: number | null;
            assign_storage_path?: number | null;
            assign_tags?: number[];
            /** @description A template with placeholders */
            assign_title?: string | null;
            assign_view_groups?: number[];
            assign_view_users?: number[];
            /** @description Without it, a stored value stays. */
            email?: {
                body: string;
                include_document?: boolean;
                subject: string;
                /** @description Addresses with commas between them */
                to: string;
            } | null;
            /** @description A list of texts. Ten asterisks in each place stand for the stored passwords. */
            passwords?: unknown;
            remove_all_correspondents?: boolean;
            remove_all_custom_fields?: boolean;
            remove_all_document_types?: boolean;
            remove_all_owners?: boolean;
            remove_all_permissions?: boolean;
            remove_all_storage_paths?: boolean;
            remove_all_tags?: boolean;
            remove_change_groups?: number[];
            remove_change_users?: number[];
            remove_correspondents?: number[];
            remove_custom_fields?: number[];
            remove_document_types?: number[];
            remove_owners?: number[];
            remove_storage_paths?: number[];
            remove_tags?: number[];
            remove_view_groups?: number[];
            remove_view_users?: number[];
            /**
             * @description * `1`: Assign something
             *     * `2`: Remove something
             *     * `3`: Send a mail
             *     * `4`: Send a web request
             *     * `5`: Remove the password of a file
             *     * `6`: Move the document to the trash
             *     * `7`: Read the text with a service
             *     * `8`: Apply suggestions of a language model
             * @enum {integer}
             */
            type?: 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8;
            /** @description Without it, a stored value stays. */
            webhook?: {
                as_json?: boolean;
                body?: string | null;
                /** @description An object with names and values. Ten asterisks in each place stand for the stored values, as long as the address is the same. */
                headers?: unknown;
                include_document?: boolean;
                /** @description An object with names and values */
                params?: unknown;
                url: string;
                use_params?: boolean;
            } | null;
        };
        PatchedWorkflowRequest: {
            /** @description The complete list, in the order in which they run. The IDs count as for the triggers. In a new workflow, all actions are new. */
            actions?: {
                ai_create_missing?: boolean;
                ai_overwrite_existing?: boolean;
                /** @description A list of names, such as `title` and `tags` */
                ai_suggestion_fields?: unknown;
                assign_change_groups?: number[];
                assign_change_users?: number[];
                assign_correspondent?: number | null;
                assign_custom_fields?: number[];
                /** @description An object. The ID of a custom field is the name of its value. */
                assign_custom_fields_values?: unknown;
                assign_document_type?: number | null;
                assign_owner?: number | null;
                assign_storage_path?: number | null;
                assign_tags?: number[];
                /** @description A template with placeholders */
                assign_title?: string | null;
                assign_view_groups?: number[];
                assign_view_users?: number[];
                /** @description Without it, a stored value stays. */
                email?: {
                    body: string;
                    include_document?: boolean;
                    subject: string;
                    /** @description Addresses with commas between them */
                    to: string;
                } | null;
                id?: number | null;
                /** @description A list of texts. Ten asterisks in each place stand for the stored passwords. */
                passwords?: unknown;
                remove_all_correspondents?: boolean;
                remove_all_custom_fields?: boolean;
                remove_all_document_types?: boolean;
                remove_all_owners?: boolean;
                remove_all_permissions?: boolean;
                remove_all_storage_paths?: boolean;
                remove_all_tags?: boolean;
                remove_change_groups?: number[];
                remove_change_users?: number[];
                remove_correspondents?: number[];
                remove_custom_fields?: number[];
                remove_document_types?: number[];
                remove_owners?: number[];
                remove_storage_paths?: number[];
                remove_tags?: number[];
                remove_view_groups?: number[];
                remove_view_users?: number[];
                /**
                 * @description * `1`: Assign something
                 *     * `2`: Remove something
                 *     * `3`: Send a mail
                 *     * `4`: Send a web request
                 *     * `5`: Remove the password of a file
                 *     * `6`: Move the document to the trash
                 *     * `7`: Read the text with a service
                 *     * `8`: Apply suggestions of a language model
                 * @enum {integer}
                 */
                type?: 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8;
                /** @description Without it, a stored value stays. */
                webhook?: {
                    as_json?: boolean;
                    body?: string | null;
                    /** @description An object with names and values. Ten asterisks in each place stand for the stored values, as long as the address is the same. */
                    headers?: unknown;
                    include_document?: boolean;
                    /** @description An object with names and values */
                    params?: unknown;
                    url: string;
                    use_params?: boolean;
                } | null;
            }[];
            approve_webhooks?: boolean;
            enabled?: boolean;
            name?: string;
            order?: number;
            /** @description The complete list. An entry with the ID of a trigger changes it, one without an ID adds one, and a trigger that is not in the list goes away. */
            triggers?: {
                /** @description A query as JSON in a text, as in the list of documents */
                filter_custom_field_query?: string | null;
                filter_filename?: string | null;
                filter_has_all_tags?: number[];
                filter_has_any_correspondents?: number[];
                filter_has_any_document_types?: number[];
                filter_has_any_storage_paths?: number[];
                filter_has_correspondent?: number | null;
                filter_has_document_type?: number | null;
                filter_has_not_correspondents?: number[];
                filter_has_not_document_types?: number[];
                filter_has_not_storage_paths?: number[];
                filter_has_not_tags?: number[];
                filter_has_storage_path?: number | null;
                filter_has_tags?: number[];
                filter_mailrule?: number | null;
                filter_path?: string | null;
                id?: number | null;
                is_insensitive?: boolean;
                match?: string;
                /**
                 * @description * `0`: None
                 *     * `1`: One of the words
                 *     * `2`: All words
                 *     * `3`: The exact text
                 *     * `4`: A regular expression
                 *     * `5`: A similar text
                 * @enum {integer}
                 */
                matching_algorithm?: 0 | 1 | 2 | 3 | 4 | 5;
                schedule_date_custom_field?: number | null;
                /** @enum {string} */
                schedule_date_field?: "added" | "created" | "modified" | "custom_field";
                schedule_is_recurring?: boolean;
                schedule_offset_days?: number;
                schedule_recurring_interval_days?: number;
                /** @description An empty list stands for all of them. Without it, a new trigger gets 1, 2 and 3. */
                sources?: (1 | 2 | 3 | 4)[];
                /**
                 * @description A new trigger needs it.
                 * @enum {integer}
                 */
                type?: 1 | 2 | 3 | 4 | 5;
            }[];
        };
        PatchedWorkflowTriggerRequest: {
            /** @description A query as JSON in a text, as in the list of documents */
            filter_custom_field_query?: string | null;
            filter_filename?: string | null;
            filter_has_all_tags?: number[];
            filter_has_any_correspondents?: number[];
            filter_has_any_document_types?: number[];
            filter_has_any_storage_paths?: number[];
            filter_has_correspondent?: number | null;
            filter_has_document_type?: number | null;
            filter_has_not_correspondents?: number[];
            filter_has_not_document_types?: number[];
            filter_has_not_storage_paths?: number[];
            filter_has_not_tags?: number[];
            filter_has_storage_path?: number | null;
            filter_has_tags?: number[];
            filter_mailrule?: number | null;
            filter_path?: string | null;
            is_insensitive?: boolean;
            match?: string;
            /**
             * @description * `0`: None
             *     * `1`: One of the words
             *     * `2`: All words
             *     * `3`: The exact text
             *     * `4`: A regular expression
             *     * `5`: A similar text
             * @enum {integer}
             */
            matching_algorithm?: 0 | 1 | 2 | 3 | 4 | 5;
            schedule_date_custom_field?: number | null;
            /** @enum {string} */
            schedule_date_field?: "added" | "created" | "modified" | "custom_field";
            schedule_is_recurring?: boolean;
            schedule_offset_days?: number;
            schedule_recurring_interval_days?: number;
            /** @description An empty list stands for all of them. Without it, a new trigger gets 1, 2 and 3. */
            sources?: (1 | 2 | 3 | 4)[];
            /**
             * @description * `1`: The import begins
             *     * `2`: A document is new
             *     * `3`: A document has changed
             *     * `4`: At a time
             *     * `5`: By hand
             * @enum {integer}
             */
            type?: 1 | 2 | 3 | 4 | 5;
        };
        PostDocumentRequest: {
            archive_serial_number?: number | null;
            correspondent?: number | null;
            /** Format: date */
            created?: string;
            custom_fields?: string;
            /** Format: binary */
            document: string;
            document_type?: number | null;
            file_size?: number | null;
            from_webui?: boolean;
            storage_path?: number | null;
            tags?: number[];
            title?: string;
        };
        /** @description `detail` has the reason as a text. A wrong request has one key for each wrong field, with a list of texts. */
        Problem: {
            [key: string]: unknown;
        };
        ProcessedMail: {
            /**
             * @description Why it failed. A mail with another status can also have a note here, for
             *     example about a file that Depaper cannot import
             */
            error: string | null;
            folder: string;
            /** Format: int64 */
            id: number;
            /**
             * Format: int64
             * @description The owner of the mail rule at that time
             */
            owner: number | null;
            /** Format: date-time */
            processed: string;
            /**
             * Format: date-time
             * @description The time in the mail. It is in the year 1900 for a mail without one
             */
            received: string;
            /**
             * Format: int64
             * @description The ID of the mail rule
             */
            rule: number;
            /** @description `SUCCESS`, `FAILED` or `PROCESSED_WO_CONSUMPTION` */
            status: string;
            subject: string;
            /** @description The number of the mail on the mail server */
            uid: string;
        };
        Profile: {
            /** @description The API token, or null if the user has none */
            auth_token: string | null;
            email: string;
            first_name: string;
            /**
             * @description Whether there is a token, for a client that does not need the token itself. Only if
             *     `fields` names it
             */
            has_auth_token?: boolean | null;
            /** @description False for an account that an identity provider has created */
            has_usable_password: boolean;
            is_mfa_enabled: boolean;
            last_name: string;
            /** @description Always the same text. A client can send it back without an effect. */
            password: string;
            /**
             * @description Whether this installation accepts password sign-in in a browser.
             *     Only returned when requested by name.
             */
            password_sign_in_enabled?: boolean | null;
            social_accounts: components["schemas"]["LinkedAccount"][];
        };
        Release: {
            body_html: string;
            html_url: string;
            name: string;
            published_at: string;
            version: string;
        };
        ReleaseNotes: {
            depaper_version: string;
            releases: components["schemas"]["Release"][];
            /**
             * Format: uint64
             * @description Depaper does not query the repository for a star count.
             */
            stars: number | null;
            /** @description API compatibility version. */
            version: string;
        };
        RemoteVersion: {
            update_available: boolean;
            /** @description Tag of the latest public release, or 0.0.0 when unavailable. */
            version: string;
        };
        RemovePdfPasswordRequest: {
            /** @description Whether the old document goes to the trash after all new ones are there. A single new document gets its archive serial number. It has no meaning with `update_document`. */
            delete_original?: boolean;
            documents: number[];
            /** @description Whether a user has started this in the web interface. The record of the task shows it. */
            from_webui?: boolean;
            /** @description Whether a new document gets the title, the date, the correspondent, the type, the storage path, the tags, the custom fields and the permissions of the old one. `true` if it is missing. */
            include_metadata?: boolean;
            /** @description The password that opens the files. Depaper keeps it nowhere. */
            password: string;
            /**
             * @description Which file is read. `latest_version`: the newest one of the document. `explicit_selection`: exactly the one with this ID. It can be the ID of an older version, and the ID of a document is also the one of its first file. `latest_version` if it is missing.
             * @enum {string}
             */
            source_mode?: "latest_version" | "explicit_selection";
            /** @description With `true`, the result is a new version of the document. Otherwise it is a new document. */
            update_document?: boolean;
        };
        ReprocessDocumentsRequest: {
            /** @description With `true`, all documents that pass the `filters` are selected, except the `excluded_documents`. Otherwise `documents` has the IDs. */
            all?: boolean;
            documents?: number[];
            excluded_documents?: number[];
            /** @description Only with `all`: the number of documents that the user has seen in the selection. If the selection has another number now, the answer is 409, and nothing changes. Only Depaper has it. */
            expected_count?: number | null;
            /** @description The parameters of the list of documents. `all` needs them, and an empty object finds all documents. With a search, send the `ordering` of the list too. Without it, or with an order by `score`, the weak documents that such a list leaves out are not selected. A list with another order shows them. */
            filters?: {
                [key: string]: unknown;
            };
            /** @description Whether a user has started this in the web interface. The record of the task shows it. */
            from_webui?: boolean;
            /** @description Request external OCR for eligible files in workflow_only mode. The service needs local approval. Without it, the worker reads the document locally. */
            remote_ocr?: boolean;
        };
        RestoreFromTrashRequest: {
            documents: number[];
        };
        RestoreStatus: {
            result: {
                [key: string]: unknown;
            };
            status: string;
        };
        RootDocument: {
            /** Format: int64 */
            root_id: number;
        };
        RotateDocumentsRequest: {
            /** @description With `true`, all documents that pass the `filters` are selected, except the `excluded_documents`. Otherwise `documents` has the IDs. */
            all?: boolean;
            /** @description A multiple of 90. All pages turn to the right by it, or to the left if it is negative. With 0 nothing happens. */
            degrees: number;
            documents?: number[];
            excluded_documents?: number[];
            /** @description Only with `all`: the number of documents that the user has seen in the selection. If the selection has another number now, the answer is 409, and nothing changes. Only Depaper has it. */
            expected_count?: number | null;
            /** @description The parameters of the list of documents. `all` needs them, and an empty object finds all documents. With a search, send the `ordering` of the list too. Without it, or with an order by `score`, the weak documents that such a list leaves out are not selected. A list with another order shows them. */
            filters?: {
                [key: string]: unknown;
            };
            /** @description Whether a user has started this in the web interface. The record of the task shows it. */
            from_webui?: boolean;
            /**
             * @description Which file is read. `latest_version`: the newest one of the document. `explicit_selection`: exactly the one with this ID. It can be the ID of an older version, and the ID of a document is also the one of its first file. `latest_version` if it is missing.
             * @enum {string}
             */
            source_mode?: "latest_version" | "explicit_selection";
        };
        RunZoneOcrBulkRequest: {
            /** @description With `true`, all documents that pass the `filters` are selected, except the `excluded_documents`. Otherwise `documents` has the IDs. */
            all?: boolean;
            documents?: number[];
            excluded_documents?: number[];
            /** @description Only with `all`: the number of documents that the user has seen in the selection. If the selection has another number now, the answer is 409, and nothing changes. Only Depaper has it. */
            expected_count?: number | null;
            /** @description The parameters of the list of documents. `all` needs them, and an empty object finds all documents. With a search, send the `ordering` of the list too. Without it, or with an order by `score`, the weak documents that such a list leaves out are not selected. A list with another order shows them. */
            filters?: {
                [key: string]: unknown;
            };
            /** @description Whether a user has started this in the web interface. The record of the task shows it. */
            from_webui?: boolean;
            /** @description Run this template even if disabled. Omit it to use matching templates. */
            template?: number | null;
        };
        RunZoneOcrRequest: {
            /** @description Whether a user has started this in the web interface. The record of the task shows it. */
            from_webui?: boolean;
            /** @description Run this template even if disabled. Omit it to use matching templates. */
            template?: number | null;
        };
        Saved: {
            success: boolean;
        };
        SavedView: {
            /** @description The columns, for example `title` and `custom_field_3` */
            display_fields: string[] | null;
            /** @enum {string|null} */
            display_mode: "table" | "smallCards" | "largeCards" | null;
            filter_rules: components["schemas"]["SavedViewFilterRule"][];
            /** @description The name of a picture */
            icon: string;
            /** Format: int64 */
            id: number;
            name: string;
            owner: number | null;
            /** Format: int32 */
            page_size: number | null;
            /** @description Only with `full_perms` */
            permissions?: {
                change: {
                    groups: number[];
                    users: number[];
                };
                view: {
                    groups: number[];
                    users: number[];
                };
            };
            /** @description The same for the sidebar. Only in version 9. */
            show_in_sidebar?: boolean;
            /**
             * @description Whether the user has the view on the dashboard. Only in version 9. In
             *     version 10, `/api/ui_settings/` has a list of these views.
             */
            show_on_dashboard?: boolean;
            /**
             * @description A value of `ordering` in the document list, without a minus. Without it,
             *     the client uses its own order.
             */
            sort_field: string | null;
            sort_reverse: boolean;
            /** @description Only with the parameter `user_access`. What the user may do with this object: see it, change it, delete it, and give it another owner or share it. The rights for the kind count too. `view` is false only in the answer to a change that took the own access away. */
            user_access?: {
                change: boolean;
                delete: boolean;
                share: boolean;
                view: boolean;
            };
            /** @description Missing with `full_perms` */
            user_can_change?: boolean;
        };
        SavedViewFilterRule: {
            /**
             * Format: int32
             * @description The number of a parameter of the document list, from 0 to 50
             */
            rule_type: number;
            /** @description The value of the parameter. Yes and no are `true` and `false`. */
            value: string | null;
        };
        SavedViewRequest: {
            /** @description Names of columns, for example `title` and `custom_field_3` */
            display_fields?: string[] | null;
            /** @enum {string|null} */
            display_mode?: "table" | "smallCards" | "largeCards" | null;
            filter_rules: {
                /**
                 * @description * `0`: title_search
                 *     * `1`: content__icontains
                 *     * `2`: archive_serial_number
                 *     * `3`: correspondent__id
                 *     * `4`: document_type__id
                 *     * `5`: is_in_inbox
                 *     * `6`: tags__id__all
                 *     * `7`: is_tagged
                 *     * `8`: created__date__lt
                 *     * `9`: created__date__gt
                 *     * `10`: created__year
                 *     * `11`: created__month
                 *     * `12`: created__day
                 *     * `13`: added__date__lt
                 *     * `14`: added__date__gt
                 *     * `15`: modified__date__lt
                 *     * `16`: modified__date__gt
                 *     * `17`: tags__id__none
                 *     * `18`: archive_serial_number__isnull
                 *     * `19`: text
                 *     * `20`: query
                 *     * `21`: more_like_id
                 *     * `22`: tags__id__in
                 *     * `23`: archive_serial_number__gt
                 *     * `24`: archive_serial_number__lt
                 *     * `25`: storage_path__id
                 *     * `26`: correspondent__id__in
                 *     * `27`: correspondent__id__none
                 *     * `28`: document_type__id__in
                 *     * `29`: document_type__id__none
                 *     * `30`: storage_path__id__in
                 *     * `31`: storage_path__id__none
                 *     * `32`: owner__id
                 *     * `33`: owner__id__in
                 *     * `34`: owner__isnull
                 *     * `35`: owner__id__none
                 *     * `36`: custom_fields__icontains
                 *     * `37`: shared_by__id
                 *     * `38`: custom_fields__id__all
                 *     * `39`: custom_fields__id__in
                 *     * `40`: custom_fields__id__none
                 *     * `41`: has_custom_fields
                 *     * `42`: custom_field_query
                 *     * `43`: created__date__lte
                 *     * `44`: created__date__gte
                 *     * `45`: added__date__lte
                 *     * `46`: added__date__gte
                 *     * `47`: mime_type
                 *     * `48`: title_search
                 *     * `49`: text
                 *     * `50`: has_duplicates
                 * @enum {integer}
                 */
                rule_type: 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20 | 21 | 22 | 23 | 24 | 25 | 26 | 27 | 28 | 29 | 30 | 31 | 32 | 33 | 34 | 35 | 36 | 37 | 38 | 39 | 40 | 41 | 42 | 43 | 44 | 45 | 46 | 47 | 48 | 49 | 50;
                value?: string | null;
            }[];
            /** @enum {string} */
            icon?: "archive" | "bank" | "basket" | "bell" | "bookmark" | "boxes" | "briefcase" | "building" | "calculator" | "calendar" | "camera" | "card-checklist" | "cash" | "chat-left-text" | "check-circle" | "clipboard" | "clock-history" | "credit-card" | "download" | "envelope" | "exclamation-triangle" | "file-earmark" | "file-earmark-check" | "file-earmark-lock" | "file-earmark-medical" | "file-earmark-person" | "file-earmark-spreadsheet" | "file-text" | "files" | "folder" | "funnel" | "gear" | "globe2" | "hash" | "heart" | "house" | "inbox" | "journals" | "list-task" | "newspaper" | "paperclip" | "people" | "person" | "printer" | "receipt" | "safe" | "search" | "send" | "shop" | "stack" | "stars" | "tag" | "tags" | "telephone" | "truck" | "upc-scan" | "wallet2";
            name: string;
            owner?: number | null;
            page_size?: number | null;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
            /** @description Only in version 9, and only for the user who asks */
            show_in_sidebar?: boolean;
            /** @description Only in version 9, and only for the user who asks */
            show_on_dashboard?: boolean;
            /** @description A value of `ordering` in the document list, without a minus */
            sort_field?: string | null;
            sort_reverse?: boolean;
        };
        SearchDocument: {
            created: string;
            /** Format: int64 */
            id: number;
            title: string;
        };
        /** @description Why a document is in the result of a search */
        SearchHit: {
            /**
             * @description A part of the text as HTML, with `<b>` around the words of the search.
             *     Empty if no complete word is in it.
             */
            highlights: string;
            /**
             * @description The same for the notes. Null if no word of the search is in them, without
             *     the parameter `query`, and without the permission to view notes.
             */
            note_highlights: string | null;
            /**
             * Format: uint64
             * @description The position in the complete result, from 1
             */
            rank: number;
            /**
             * Format: double
             * @description Between 0 and 1. The best word match has 1. Similar documents have 0.
             */
            score: number;
        };
        /**
         * @description How many documents have each object. All objects are here that the user can
         *     see, also with the count 0. In a list, the counts are for all pages.
         */
        SelectionData: {
            selected_correspondents: components["schemas"]["DocumentCount"][];
            selected_custom_fields: components["schemas"]["DocumentCount"][];
            selected_document_types: components["schemas"]["DocumentCount"][];
            selected_storage_paths: components["schemas"]["DocumentCount"][];
            selected_tags: components["schemas"]["DocumentCount"][];
        };
        /** @description What the next document or the next page gets */
        SettingInUse: {
            /**
             * @description False if Depaper only stores the setting, for a function that comes later. The two
             *     fields below are null then
             */
            has_effect: boolean;
            /** @description Why the worker uses local OCR. Present only for an inactive remote OCR engine. */
            inactive_reason?: string | null;
            /**
             * @description `configuration` for a value that is saved here, `environment`, `default`, or `user_args`
             *     for an option in `user_args`, which wins over the setting
             */
            source: components["schemas"]["Source"] | (null);
            /**
             * @description Null if there is no value, and for `user_args` and `app_logo`. The options can have the
             *     password of a service
             */
            value: (boolean | number | string) | (null);
            /** @description The environment variable that counts if nothing is saved */
            variable: string;
        };
        ShareLink: {
            /** Format: date-time */
            created: string;
            /**
             * Format: int64
             * @description The ID of the document, or of the version that the link always sends
             */
            document: number;
            /** @description Empty if you cannot see the document */
            document_title: string;
            /**
             * Format: date-time
             * @description Null for a link without an end
             */
            expiration: string | null;
            /** @description `archive` or `original` */
            file_version: string;
            /** Format: int64 */
            id: number;
            /** @description Only with the parameter `link_details`. Only Depaper has it. */
            link_details?: components["schemas"]["ShareLinkDetails"];
            /**
             * Format: int64
             * @description Only Depaper returns this field. Absent when the link follows uploads.
             */
            pinned_version?: number;
            /** @description The last part of the public address, which is `/share/<slug>` */
            slug: string;
        };
        ShareLinkBundle: {
            /** Format: date-time */
            built_at: string | null;
            /** @description Only with the parameter `bundle_details`. Only Depaper has it. */
            bundle_details?: components["schemas"]["ShareLinkDetails"];
            /** Format: date-time */
            created: string;
            /** Format: uint */
            document_count: number;
            /**
             * @description The IDs of the documents, or of the versions that the bundle always has. Those in
             *     the trash are not in the list.
             */
            documents: number[];
            /**
             * Format: date-time
             * @description Null for a link without an end
             */
            expiration: string | null;
            /** @description `archive` or `original` */
            file_version: string;
            /** Format: int64 */
            id: number;
            /** @description Why there is no ZIP file */
            last_error: components["schemas"]["ShareLinkBundleError"] | (null);
            /**
             * Format: int64
             * @description Null until the ZIP file is there
             */
            size_bytes: number | null;
            /** @description The last part of the public address, which is `/share/<slug>` */
            slug: string;
            /** @description `pending`, `processing`, `ready` or `failed` */
            status: string;
        };
        ShareLinkBundleCreateRequest: {
            /** @description The IDs of documents, or of versions that the bundle always has */
            document_ids: number[];
            /** @description The link ends after these days. Without it, it has no end. */
            expiration_days?: number | null;
            /** @enum {string} */
            file_version?: "archive" | "original";
        };
        ShareLinkBundleError: {
            /** Format: int64 */
            bundle_id: number | null;
            /**
             * @description `FileMissing`, `Interrupted`, `NoDocuments`, `PackingError`, `PermissionDenied`,
             *     `StorageError`, `StorageFull` or `DatabaseError`. A bundle of an old installation
             *     can have another one.
             */
            exception_type: string | null;
            /** @description In English */
            message: string | null;
            timestamp: string | null;
        };
        ShareLinkCreateRequest: {
            /** @description The ID of a document, or of a version that the link always sends */
            document: number;
            /** Format: date-time */
            expiration?: string | null;
            /** @enum {string} */
            file_version?: "archive" | "original";
        };
        ShareLinkCreator: {
            /** Format: int64 */
            id: number;
            username: string;
        };
        ShareLinkDetails: {
            /** @description Whether you may delete the link */
            can_be_deleted: boolean;
            /** @description Null if the account is gone, or if you may not see it */
            creator: components["schemas"]["ShareLinkCreator"] | (null);
            /**
             * @description `works`, `expired`, `creator_without_right`, or `file_missing` for one document,
             *     and `waiting` or `failed` for the ZIP file of a bundle. With
             *     `creator_without_right`, the account of the creator is gone or inactive, or it
             *     cannot open a document anymore.
             */
            state: string;
        };
        /** @enum {string} */
        Source: "configuration" | "environment" | "default" | "user_args";
        StartTaskRequest: {
            task_type: string;
        };
        StartedMailFetch: {
            /** @description Always `OK`. The list of tasks has the result later */
            result: string;
        };
        StartedRestore: {
            /** Format: int64 */
            id: number;
            task_id: string;
        };
        StartedTask: {
            /** @description The number of the new task */
            task_id: string;
        };
        /**
         * @description How much the archive has. Everything counts only what the user can see. A
         *     superuser and a user with `view_global_statistics` get the numbers of the
         *     whole archive. Documents in the trash and older versions do not count.
         */
        Statistics: {
            /**
             * Format: uint64
             * @description The characters in the texts of all documents
             */
            character_count: number;
            /**
             * @description Only Depaper has this. False for some time after an update of the server,
             *     while it still counts the texts of an older version
             */
            character_count_is_complete: boolean;
            /** Format: uint64 */
            correspondent_count: number;
            /**
             * Format: int64
             * @description The highest archive serial number, or 0 if no document has one
             */
            current_asn: number;
            /** @description The types of the original files, the largest number first */
            document_file_type_counts: components["schemas"]["FileTypeCount"][];
            /** Format: uint64 */
            document_type_count: number;
            /**
             * Format: uint64
             * @description The documents with an inbox tag. Null if there is no such tag.
             */
            documents_inbox: number | null;
            /** Format: uint64 */
            documents_total: number;
            /**
             * Format: int64
             * @description The first inbox tag, or null
             */
            inbox_tag: number | null;
            /** @description All inbox tags, or null */
            inbox_tags: number[] | null;
            /** Format: uint64 */
            storage_path_count: number;
            /** Format: uint64 */
            tag_count: number;
        };
        StoragePath: {
            /**
             * Format: int64
             * @description Missing in the answer to a creation.
             */
            document_count?: number;
            /** Format: int64 */
            id: number;
            is_insensitive: boolean;
            match: string;
            /** Format: int32 */
            matching_algorithm: number;
            name: string;
            owner: number | null;
            /** @description The template of the file name */
            path: string;
            /** @description Only with `full_perms` */
            permissions?: {
                change: {
                    groups: number[];
                    users: number[];
                };
                view: {
                    groups: number[];
                    users: number[];
                };
            };
            slug: string;
            /** @description Only with the parameter `user_access`. What the user may do with this object: see it, change it, delete it, and give it another owner or share it. The rights for the kind count too. `view` is false only in the answer to a change that took the own access away. */
            user_access?: {
                change: boolean;
                delete: boolean;
                share: boolean;
                view: boolean;
            };
            /** @description Missing with `full_perms` */
            user_can_change?: boolean;
        };
        StoragePathRequest: {
            is_insensitive?: boolean;
            match?: string;
            /**
             * @description * `0`: None
             *     * `1`: Any word
             *     * `2`: All words
             *     * `3`: Exact text
             *     * `4`: Regular expression
             *     * `5`: Fuzzy
             *     * `6`: Automatic
             * @enum {integer}
             */
            matching_algorithm?: 0 | 1 | 2 | 3 | 4 | 5 | 6;
            name: string;
            owner?: number | null;
            /** @description The template of the file name, below the folder of the documents. */
            path: string;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
        };
        StoragePathTestRequest: {
            document: number;
            /** @description A template for the names of files. */
            path: string;
        };
        /**
         * @description The name that the first file of the document would get from the template. It
         *     is `null` for a template with a mistake, and empty if the file would keep its
         *     default name.
         */
        StoragePathTestResult: string | null;
        /** @description Everything is for the asking user. Values that the document has already can be here too. */
        Suggestions: {
            correspondents: number[];
            /** @description The first dates in the text, in the order of the calendar and in the form YYYY-MM-DD */
            dates: string[];
            document_types: number[];
            storage_paths: number[];
            tags: number[];
        };
        SystemDatabase: {
            error: string | null;
            migration_status: components["schemas"]["SystemMigrations"];
            status: components["schemas"]["SystemState"];
            /** @description `postgresql`, `mysql` or `sqlite` */
            type: string;
            /** @description The name of the database or the SQLite file, without its directory */
            url: string;
        };
        SystemFolder: {
            /** Format: uint64 */
            available: number | null;
            error: string | null;
            /** @description `data`, `media`, `scratch` or `consumption` */
            name: string;
            status: components["schemas"]["SystemState"];
            /**
             * Format: uint64
             * @description The size of its disk in bytes
             */
            total: number | null;
        };
        /** @description The files that wait for their import */
        SystemImports: {
            error: string | null;
            status: components["schemas"]["SystemState"];
            /** Format: uint64 */
            waiting: number;
            /** @description When the oldest one came */
            waiting_since: string | null;
        };
        /**
         * @description How the server was installed.
         * @enum {string}
         */
        SystemInstallType: "bare-metal" | "docker" | "kubernetes";
        /** @description The regular fetch of mails */
        SystemMail: {
            error: string | null;
            last_run: string | null;
            status: components["schemas"]["SystemState"];
        };
        SystemMigrations: {
            latest_migration: string;
            /** @description Always empty. The server does not start before it has applied all of them */
            unapplied_migrations: string[];
        };
        /** @description What only Depaper has */
        SystemOfDepaper: {
            folders: components["schemas"]["SystemFolder"][];
            imports: components["schemas"]["SystemImports"];
            mail: components["schemas"]["SystemMail"];
            /** @description The programs that are missing */
            programs: components["schemas"]["SystemProgram"][];
        };
        SystemProgram: {
            error: string | null;
            name: string;
            status: components["schemas"]["SystemState"];
        };
        /**
         * @description How a part of the server is. With `WARNING`, somebody should look at it. With `ERROR`, it
         *     does not work. With `DISABLED`, this server does not have it
         * @enum {string}
         */
        SystemState: "OK" | "WARNING" | "ERROR" | "DISABLED";
        /**
         * @description The state of the server and its parts. Each state other than `OK` has a
         *     sentence with the reason
         */
        SystemStatus: {
            database: components["schemas"]["SystemDatabase"];
            depaper: components["schemas"]["SystemOfDepaper"];
            /** @description The version of Depaper */
            depaper_version: string;
            install_type: components["schemas"]["SystemInstallType"];
            /** @description The version of paperless-ngx whose API this server follows */
            pngx_version: string;
            server_os: string;
            storage: components["schemas"]["SystemStorage"];
            tasks: components["schemas"]["SystemTasks"];
        };
        /** @description The disk with the files of the documents, in bytes. Null if it does not answer */
        SystemStorage: {
            /** Format: uint64 */
            available: number | null;
            /** Format: uint64 */
            total: number | null;
        };
        /** @description The tasks of the last days */
        SystemTaskSummary: {
            /** Format: int64 */
            days: number;
            /** Format: uint64 */
            failure_count: number;
            /** Format: uint64 */
            pending_count: number;
            /** Format: uint64 */
            success_count: number;
            /** Format: uint64 */
            total_count: number;
        };
        SystemTasks: {
            celery_error: string | null;
            /** @description The queue of this server */
            celery_status: components["schemas"]["SystemState"];
            /** @description Always empty */
            celery_url: string;
            classifier_error: string | null;
            /**
             * @description The last training that has succeeded. The server only learns when something is new, so
             *     an old time is no problem
             */
            classifier_last_trained: string | null;
            classifier_status: components["schemas"]["SystemState"];
            index_error: string | null;
            index_last_modified: string | null;
            index_status: components["schemas"]["SystemState"];
            llmindex_error: string | null;
            llmindex_last_modified: string | null;
            llmindex_status: components["schemas"]["SystemState"];
            redis_error: string | null;
            redis_status: components["schemas"]["SystemState"];
            /** @description Always empty. Depaper needs no message broker, its queue is in the database */
            redis_url: string;
            sanity_check_error: string | null;
            sanity_check_last_run: string | null;
            sanity_check_status: components["schemas"]["SystemState"];
            summary: components["schemas"]["SystemTaskSummary"];
        };
        Tag: {
            /** @description The tags below this one, in the order of the list */
            children: components["schemas"]["Tag"][];
            /** @description `#RRGGBB` */
            color: string;
            /**
             * Format: int64
             * @description Missing in the answer to a creation.
             */
            document_count?: number;
            /** Format: int64 */
            id: number;
            is_inbox_tag: boolean;
            is_insensitive: boolean;
            match: string;
            /** Format: int32 */
            matching_algorithm: number;
            name: string;
            owner: number | null;
            /**
             * Format: int64
             * @description The ID of the tag above this one
             */
            parent: number | null;
            /** @description Only with `full_perms` */
            permissions?: {
                change: {
                    groups: number[];
                    users: number[];
                };
                view: {
                    groups: number[];
                    users: number[];
                };
            };
            slug: string;
            /** @description Black or white, whatever is readable on the color */
            text_color: string;
            /** @description Only with the parameter `user_access`. What the user may do with this object: see it, change it, delete it, and give it another owner or share it. The rights for the kind count too. `view` is false only in the answer to a change that took the own access away. */
            user_access?: {
                change: boolean;
                delete: boolean;
                share: boolean;
                view: boolean;
            };
            /** @description Missing with `full_perms` */
            user_can_change?: boolean;
        };
        TagRequest: {
            color?: string;
            /** @description Old values to compare with the current values before saving */
            expected?: {
                [key: string]: unknown;
            };
            is_inbox_tag?: boolean;
            is_insensitive?: boolean;
            match?: string;
            /**
             * @description * `0`: None
             *     * `1`: Any word
             *     * `2`: All words
             *     * `3`: Exact text
             *     * `4`: Regular expression
             *     * `5`: Fuzzy
             *     * `6`: Automatic
             * @enum {integer}
             */
            matching_algorithm?: 0 | 1 | 2 | 3 | 4 | 5 | 6;
            name: string;
            owner?: number | null;
            parent?: number | null;
            set_permissions?: {
                change?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
                view?: {
                    groups?: number[] | null;
                    users?: number[] | null;
                };
            };
        };
        Task: {
            /** @description Whether a user has seen the result */
            acknowledged: boolean;
            /** Format: date-time */
            date_created: string;
            /** Format: date-time */
            date_done: string | null;
            /** Format: date-time */
            date_started: string | null;
            /**
             * Format: double
             * @description The time of the work
             */
            duration_seconds: number | null;
            /** Format: int64 */
            id: number;
            /**
             * @description What the task got. It is empty if the task is about a document that you
             *     cannot see.
             */
            input_data: {
                [key: string]: unknown;
            };
            /** Format: int64 */
            owner: number | null;
            /** @description The new document, or the one that has the file already */
            related_document_ids: number[];
            /**
             * @description What came out. Null for a task without a result. `missing` is there if
             *     the new document does not have everything of its file. It is a list of
             *     sentences in the language of the request
             */
            result_data: {
                [key: string]: unknown;
            } | null;
            /** @description `pending`, `started`, `success`, `failure` or `revoked` */
            status: string;
            status_display: string;
            /** @description The number that the client got after an upload */
            task_id: string;
            task_type: string;
            task_type_display: string;
            /** @description What started the task */
            trigger_source: string;
            trigger_source_display: string;
            /**
             * Format: double
             * @description The time before the work
             */
            wait_time_seconds: number | null;
        };
        Task2: {
            /** @description Whether a user has seen the result */
            acknowledged: boolean;
            /** Format: date-time */
            date_created: string;
            /** Format: date-time */
            date_done: string | null;
            /** Format: date-time */
            date_started: string | null;
            /**
             * Format: double
             * @description The time of the work
             */
            duration_seconds: number | null;
            /** Format: int64 */
            id: number;
            /**
             * @description What the task got. It is empty if the task is about a document that you
             *     cannot see.
             */
            input_data: {
                [key: string]: unknown;
            };
            /** Format: int64 */
            owner: number | null;
            /** @description The new document, or the one that has the file already */
            related_document_ids: number[];
            /**
             * @description What came out. Null for a task without a result. `missing` is there if
             *     the new document does not have everything of its file. It is a list of
             *     sentences in the language of the request
             */
            result_data: {
                [key: string]: unknown;
            } | null;
            /** @description `pending`, `started`, `success`, `failure` or `revoked` */
            status: string;
            status_display: string;
            /** @description The number that the client got after an upload */
            task_id: string;
            task_type: string;
            task_type_display: string;
            /** @description What started the task */
            trigger_source: string;
            trigger_source_display: string;
            /**
             * Format: double
             * @description The time before the work
             */
            wait_time_seconds: number | null;
        };
        TaskCounts: {
            /** Format: int64 */
            all: number;
            /** Format: int64 */
            completed: number;
            /**
             * Format: int64
             * @description `pending` and `started`
             */
            in_progress: number;
            /**
             * Format: int64
             * @description `failure` and `revoked`
             */
            needs_attention: number;
            /**
             * @description Only with the parameter `with_choices`: how many of these tasks each
             *     `task_type` has. One without a task is missing.
             */
            task_types?: {
                [key: string]: number;
            };
            /** @description The same for each `trigger_source`. */
            trigger_sources?: {
                [key: string]: number;
            };
        };
        /** @description The form of version 9. */
        TaskOfVersion9: {
            acknowledged: boolean;
            /** Format: date-time */
            date_created: string;
            /** Format: date-time */
            date_done: string | null;
            duplicate_documents: components["schemas"]["DuplicateOfTask"][];
            /** Format: int64 */
            id: number;
            /** Format: int64 */
            owner: number | null;
            /**
             * Format: int64
             * @description The new document, or the one that has the file already
             */
            related_document: number | null;
            /** @description A sentence about the result */
            result: string | null;
            /** @description The status in capitals */
            status: string;
            task_file_name: string | null;
            task_id: string;
            task_name: string;
            /** @description `auto_task`, `scheduled_task` or `manual_task` */
            type: string;
        };
        /** @description The tasks of one kind in the period. */
        TaskSummary: {
            /** Format: double */
            avg_duration_seconds: number | null;
            /** Format: double */
            avg_wait_time_seconds: number | null;
            /** Format: int64 */
            failure_count: number;
            /** Format: date-time */
            last_failure: string | null;
            /**
             * Format: date-time
             * @description When the newest task was added
             */
            last_run: string;
            /**
             * Format: date-time
             * @description When the last one succeeded
             */
            last_success: string | null;
            /** Format: int64 */
            pending_count: number;
            /** Format: int64 */
            success_count: number;
            task_type: string;
            /** Format: int64 */
            total_count: number;
        };
        Token: {
            token: string;
        };
        TokenRequest: {
            code?: string;
            password: string;
            username: string;
        };
        TrashRequest: {
            /** @enum {string} */
            action: "restore" | "empty";
            /** @description The IDs of entries in the trash. `restore` needs them. Without them, `empty` removes everything that you see in the trash. */
            documents?: number[];
        };
        TrashResult: {
            /** @description The IDs that were restored, or that are gone now */
            doc_ids: number[];
            /** @description `OK` */
            result: string;
        };
        UiSettings: {
            /** @description Codes such as `view_document`, with the ones of the groups */
            permissions: string[];
            /** @description The preferences of the user, and the values of the server */
            settings: {
                [key: string]: unknown;
            };
            user: components["schemas"]["Myself"];
        };
        UiSettingsRequest: {
            settings: {
                [key: string]: unknown;
            };
        };
        User: {
            /** Format: date-time */
            date_joined: string;
            email: string;
            first_name: string;
            /** @description IDs of groups */
            groups: number[];
            /** Format: int64 */
            id: number;
            /**
             * @description Codes such as `documents.view_document` from the groups. A superuser has
             *     all of them.
             */
            inherited_permissions: string[];
            is_active: boolean;
            is_mfa_enabled: boolean;
            is_staff: boolean;
            is_superuser: boolean;
            last_name: string;
            /** @description Always the same text. A client can send it back without an effect. */
            password: string;
            /** @description Codes such as `view_document`, without the ones of the groups */
            user_permissions: string[];
            username: string;
        };
        UserRequest: {
            /** Format: date-time */
            date_joined?: string;
            email?: string;
            first_name?: string;
            groups?: number[];
            is_active?: boolean;
            is_staff?: boolean;
            is_superuser?: boolean;
            last_name?: string;
            password?: string;
            user_permissions?: string[];
            username: string;
        };
        VersionShareLinkCreateRequest: {
            /** Format: date-time */
            expiration?: string | null;
            /** @enum {string} */
            file_version?: "archive" | "original";
        };
        Workflow: {
            /** @description In the order in which they run */
            actions: components["schemas"]["WorkflowAction"][];
            enabled: boolean;
            /** Format: int64 */
            id: number;
            /** @description A local administrator must save the mail actions before they can send. */
            mail_needs_review?: boolean;
            name: string;
            /**
             * Format: int32
             * @description The workflows run in the order of this number.
             */
            order: number;
            /** @description Only after restoring a schedule from an export without run history. */
            schedule_needs_review?: boolean;
            triggers: components["schemas"]["WorkflowTrigger"][];
            /** @description A local administrator must confirm these webhooks before delivery. */
            webhook_needs_review?: boolean;
        };
        WorkflowAction: {
            ai_create_missing: boolean;
            ai_overwrite_existing: boolean;
            /** @description Names of fields, such as `title` and `tags` */
            ai_suggestion_fields: string[] | null;
            assign_change_groups: number[];
            assign_change_users: number[];
            /** Format: int64 */
            assign_correspondent: number | null;
            assign_custom_fields: number[];
            /** @description The ID of a custom field is the name of its value. */
            assign_custom_fields_values: {
                [key: string]: unknown;
            } | null;
            /** Format: int64 */
            assign_document_type: number | null;
            /**
             * Format: int64
             * @description The ID of a user
             */
            assign_owner: number | null;
            /** Format: int64 */
            assign_storage_path: number | null;
            assign_tags: number[];
            /** @description A template with placeholders */
            assign_title: string | null;
            assign_view_groups: number[];
            assign_view_users: number[];
            email: components["schemas"]["WorkflowEmail"] | (null);
            /** Format: int64 */
            id: number;
            /**
             * @description For protected files. A user who may not change workflows gets ten asterisks for each
             *     password.
             */
            passwords: string[] | null;
            remove_all_correspondents: boolean;
            remove_all_custom_fields: boolean;
            remove_all_document_types: boolean;
            remove_all_owners: boolean;
            remove_all_permissions: boolean;
            remove_all_storage_paths: boolean;
            remove_all_tags: boolean;
            remove_change_groups: number[];
            remove_change_users: number[];
            remove_correspondents: number[];
            remove_custom_fields: number[];
            remove_document_types: number[];
            remove_owners: number[];
            remove_storage_paths: number[];
            remove_tags: number[];
            remove_view_groups: number[];
            remove_view_users: number[];
            /**
             * Format: int32
             * @description 1 assign, 2 remove, 3 a mail, 4 a webhook, 5 remove a password, 6 the trash, 7 an
             *     external OCR service, 8 suggestions of a language model
             */
            type: number;
            webhook: components["schemas"]["WorkflowWebhook"] | (null);
        };
        WorkflowActionRequest: {
            ai_create_missing?: boolean;
            ai_overwrite_existing?: boolean;
            /** @description A list of names, such as `title` and `tags` */
            ai_suggestion_fields?: unknown;
            assign_change_groups?: number[];
            assign_change_users?: number[];
            assign_correspondent?: number | null;
            assign_custom_fields?: number[];
            /** @description An object. The ID of a custom field is the name of its value. */
            assign_custom_fields_values?: unknown;
            assign_document_type?: number | null;
            assign_owner?: number | null;
            assign_storage_path?: number | null;
            assign_tags?: number[];
            /** @description A template with placeholders */
            assign_title?: string | null;
            assign_view_groups?: number[];
            assign_view_users?: number[];
            /** @description Without it, a stored value stays. */
            email?: {
                body: string;
                include_document?: boolean;
                subject: string;
                /** @description Addresses with commas between them */
                to: string;
            } | null;
            /** @description A list of texts. Ten asterisks in each place stand for the stored passwords. */
            passwords?: unknown;
            remove_all_correspondents?: boolean;
            remove_all_custom_fields?: boolean;
            remove_all_document_types?: boolean;
            remove_all_owners?: boolean;
            remove_all_permissions?: boolean;
            remove_all_storage_paths?: boolean;
            remove_all_tags?: boolean;
            remove_change_groups?: number[];
            remove_change_users?: number[];
            remove_correspondents?: number[];
            remove_custom_fields?: number[];
            remove_document_types?: number[];
            remove_owners?: number[];
            remove_storage_paths?: number[];
            remove_tags?: number[];
            remove_view_groups?: number[];
            remove_view_users?: number[];
            /**
             * @description * `1`: Assign something
             *     * `2`: Remove something
             *     * `3`: Send a mail
             *     * `4`: Send a web request
             *     * `5`: Remove the password of a file
             *     * `6`: Move the document to the trash
             *     * `7`: Read the text with a service
             *     * `8`: Apply suggestions of a language model
             * @enum {integer}
             */
            type?: 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8;
            /** @description Without it, a stored value stays. */
            webhook?: {
                as_json?: boolean;
                body?: string | null;
                /** @description An object with names and values. Ten asterisks in each place stand for the stored values, as long as the address is the same. */
                headers?: unknown;
                include_document?: boolean;
                /** @description An object with names and values */
                params?: unknown;
                url: string;
                use_params?: boolean;
            } | null;
        };
        WorkflowEmail: {
            /** @description A template with placeholders */
            body: string;
            /** Format: int64 */
            id: number;
            include_document: boolean;
            /** @description A template with placeholders */
            subject: string;
            /** @description Addresses with commas between them */
            to: string;
        };
        WorkflowRequest: {
            /** @description The complete list, in the order in which they run. The IDs count as for the triggers. In a new workflow, all actions are new. */
            actions: {
                ai_create_missing?: boolean;
                ai_overwrite_existing?: boolean;
                /** @description A list of names, such as `title` and `tags` */
                ai_suggestion_fields?: unknown;
                assign_change_groups?: number[];
                assign_change_users?: number[];
                assign_correspondent?: number | null;
                assign_custom_fields?: number[];
                /** @description An object. The ID of a custom field is the name of its value. */
                assign_custom_fields_values?: unknown;
                assign_document_type?: number | null;
                assign_owner?: number | null;
                assign_storage_path?: number | null;
                assign_tags?: number[];
                /** @description A template with placeholders */
                assign_title?: string | null;
                assign_view_groups?: number[];
                assign_view_users?: number[];
                /** @description Without it, a stored value stays. */
                email?: {
                    body: string;
                    include_document?: boolean;
                    subject: string;
                    /** @description Addresses with commas between them */
                    to: string;
                } | null;
                id?: number | null;
                /** @description A list of texts. Ten asterisks in each place stand for the stored passwords. */
                passwords?: unknown;
                remove_all_correspondents?: boolean;
                remove_all_custom_fields?: boolean;
                remove_all_document_types?: boolean;
                remove_all_owners?: boolean;
                remove_all_permissions?: boolean;
                remove_all_storage_paths?: boolean;
                remove_all_tags?: boolean;
                remove_change_groups?: number[];
                remove_change_users?: number[];
                remove_correspondents?: number[];
                remove_custom_fields?: number[];
                remove_document_types?: number[];
                remove_owners?: number[];
                remove_storage_paths?: number[];
                remove_tags?: number[];
                remove_view_groups?: number[];
                remove_view_users?: number[];
                /**
                 * @description * `1`: Assign something
                 *     * `2`: Remove something
                 *     * `3`: Send a mail
                 *     * `4`: Send a web request
                 *     * `5`: Remove the password of a file
                 *     * `6`: Move the document to the trash
                 *     * `7`: Read the text with a service
                 *     * `8`: Apply suggestions of a language model
                 * @enum {integer}
                 */
                type?: 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8;
                /** @description Without it, a stored value stays. */
                webhook?: {
                    as_json?: boolean;
                    body?: string | null;
                    /** @description An object with names and values. Ten asterisks in each place stand for the stored values, as long as the address is the same. */
                    headers?: unknown;
                    include_document?: boolean;
                    /** @description An object with names and values */
                    params?: unknown;
                    url: string;
                    use_params?: boolean;
                } | null;
            }[];
            approve_webhooks?: boolean;
            enabled?: boolean;
            name: string;
            order?: number;
            /** @description The complete list. An entry with the ID of a trigger changes it, one without an ID adds one, and a trigger that is not in the list goes away. */
            triggers: {
                /** @description A query as JSON in a text, as in the list of documents */
                filter_custom_field_query?: string | null;
                filter_filename?: string | null;
                filter_has_all_tags?: number[];
                filter_has_any_correspondents?: number[];
                filter_has_any_document_types?: number[];
                filter_has_any_storage_paths?: number[];
                filter_has_correspondent?: number | null;
                filter_has_document_type?: number | null;
                filter_has_not_correspondents?: number[];
                filter_has_not_document_types?: number[];
                filter_has_not_storage_paths?: number[];
                filter_has_not_tags?: number[];
                filter_has_storage_path?: number | null;
                filter_has_tags?: number[];
                filter_mailrule?: number | null;
                filter_path?: string | null;
                id?: number | null;
                is_insensitive?: boolean;
                match?: string;
                /**
                 * @description * `0`: None
                 *     * `1`: One of the words
                 *     * `2`: All words
                 *     * `3`: The exact text
                 *     * `4`: A regular expression
                 *     * `5`: A similar text
                 * @enum {integer}
                 */
                matching_algorithm?: 0 | 1 | 2 | 3 | 4 | 5;
                schedule_date_custom_field?: number | null;
                /** @enum {string} */
                schedule_date_field?: "added" | "created" | "modified" | "custom_field";
                schedule_is_recurring?: boolean;
                schedule_offset_days?: number;
                schedule_recurring_interval_days?: number;
                /** @description An empty list stands for all of them. Without it, a new trigger gets 1, 2 and 3. */
                sources?: (1 | 2 | 3 | 4)[];
                /**
                 * @description A new trigger needs it.
                 * @enum {integer}
                 */
                type?: 1 | 2 | 3 | 4 | 5;
            }[];
        };
        WorkflowSchedulePreview: {
            /** @description Only a superuser can count the entire archive. */
            all_documents: boolean;
            /**
             * Format: uint
             * @description Distinct visible documents due now. Null if a filter failed or the time ran out.
             */
            due: number | null;
        };
        WorkflowSchedulePreviewRequest: {
            /** @description For new schedules, send the complete triggers. For a saved trigger, send its ID and changes. */
            triggers: {
                /** @description A query as JSON in a text, as in the list of documents */
                filter_custom_field_query?: string | null;
                filter_filename?: string | null;
                filter_has_all_tags?: number[];
                filter_has_any_correspondents?: number[];
                filter_has_any_document_types?: number[];
                filter_has_any_storage_paths?: number[];
                filter_has_correspondent?: number | null;
                filter_has_document_type?: number | null;
                filter_has_not_correspondents?: number[];
                filter_has_not_document_types?: number[];
                filter_has_not_storage_paths?: number[];
                filter_has_not_tags?: number[];
                filter_has_storage_path?: number | null;
                filter_has_tags?: number[];
                filter_mailrule?: number | null;
                filter_path?: string | null;
                id?: number | null;
                is_insensitive?: boolean;
                match?: string;
                /**
                 * @description * `0`: None
                 *     * `1`: One of the words
                 *     * `2`: All words
                 *     * `3`: The exact text
                 *     * `4`: A regular expression
                 *     * `5`: A similar text
                 * @enum {integer}
                 */
                matching_algorithm?: 0 | 1 | 2 | 3 | 4 | 5;
                schedule_date_custom_field?: number | null;
                /** @enum {string} */
                schedule_date_field?: "added" | "created" | "modified" | "custom_field";
                schedule_is_recurring?: boolean;
                schedule_offset_days?: number;
                schedule_recurring_interval_days?: number;
                /** @description An empty list stands for all of them. Without it, a new trigger gets 1, 2 and 3. */
                sources?: (1 | 2 | 3 | 4)[];
                /**
                 * @description A new trigger needs it.
                 * @enum {integer}
                 */
                type?: 1 | 2 | 3 | 4 | 5;
            }[];
            /** @description Use this workflow's previous runs. Omit for a new workflow. */
            workflow?: number;
        };
        WorkflowTrigger: {
            /** @description A query as JSON in a text */
            filter_custom_field_query: string | null;
            filter_filename: string | null;
            filter_has_all_tags: number[];
            filter_has_any_correspondents: number[];
            filter_has_any_document_types: number[];
            filter_has_any_storage_paths: number[];
            /** Format: int64 */
            filter_has_correspondent: number | null;
            /** Format: int64 */
            filter_has_document_type: number | null;
            filter_has_not_correspondents: number[];
            filter_has_not_document_types: number[];
            filter_has_not_storage_paths: number[];
            filter_has_not_tags: number[];
            /** Format: int64 */
            filter_has_storage_path: number | null;
            /** @description One of these tags */
            filter_has_tags: number[];
            /**
             * Format: int64
             * @description The ID of a mail rule
             */
            filter_mailrule: number | null;
            filter_path: string | null;
            /** Format: int64 */
            id: number;
            is_insensitive: boolean;
            match: string;
            /**
             * Format: int32
             * @description 0 none, 1 one of the words, 2 all words, 3 the exact text, 4 a regular expression, 5 a
             *     similar text
             */
            matching_algorithm: number;
            /** Format: int64 */
            schedule_date_custom_field: number | null;
            /** @description `added`, `created`, `modified` or `custom_field` */
            schedule_date_field: string;
            schedule_is_recurring: boolean;
            /**
             * Format: int32
             * @description Days after the date, or before it with a minus
             */
            schedule_offset_days: number;
            /** Format: int32 */
            schedule_recurring_interval_days: number;
            /**
             * @description 1 the consumption folder, 2 the API, 3 a mail, 4 the web interface. An empty list
             *     stands for all of them.
             */
            sources: number[];
            /**
             * Format: int32
             * @description 1 the import begins, 2 a document is new, 3 a document has changed, 4 at a time, 5 by
             *     hand
             */
            type: number;
        };
        WorkflowTriggerRequest: {
            /** @description A query as JSON in a text, as in the list of documents */
            filter_custom_field_query?: string | null;
            filter_filename?: string | null;
            filter_has_all_tags?: number[];
            filter_has_any_correspondents?: number[];
            filter_has_any_document_types?: number[];
            filter_has_any_storage_paths?: number[];
            filter_has_correspondent?: number | null;
            filter_has_document_type?: number | null;
            filter_has_not_correspondents?: number[];
            filter_has_not_document_types?: number[];
            filter_has_not_storage_paths?: number[];
            filter_has_not_tags?: number[];
            filter_has_storage_path?: number | null;
            filter_has_tags?: number[];
            filter_mailrule?: number | null;
            filter_path?: string | null;
            is_insensitive?: boolean;
            match?: string;
            /**
             * @description * `0`: None
             *     * `1`: One of the words
             *     * `2`: All words
             *     * `3`: The exact text
             *     * `4`: A regular expression
             *     * `5`: A similar text
             * @enum {integer}
             */
            matching_algorithm?: 0 | 1 | 2 | 3 | 4 | 5;
            schedule_date_custom_field?: number | null;
            /** @enum {string} */
            schedule_date_field?: "added" | "created" | "modified" | "custom_field";
            schedule_is_recurring?: boolean;
            schedule_offset_days?: number;
            schedule_recurring_interval_days?: number;
            /** @description An empty list stands for all of them. Without it, a new trigger gets 1, 2 and 3. */
            sources?: (1 | 2 | 3 | 4)[];
            /**
             * @description * `1`: The import begins
             *     * `2`: A document is new
             *     * `3`: A document has changed
             *     * `4`: At a time
             *     * `5`: By hand
             * @enum {integer}
             */
            type: 1 | 2 | 3 | 4 | 5;
        };
        WorkflowWebhook: {
            as_json: boolean;
            body: string | null;
            /**
             * @description Names and values. A user who may not change workflows gets ten asterisks for each
             *     value.
             */
            headers: {
                [key: string]: unknown;
            } | null;
            /** Format: int64 */
            id: number;
            include_document: boolean;
            /** @description Names and values. The values are templates. */
            params: {
                [key: string]: unknown;
            } | null;
            url: string;
            /** @description Whether `params` are the content, and not `body` */
            use_params: boolean;
        };
        ZoneOcrResult: components["schemas"]["BulkEditStarted"] | {
            reason: string;
            result: string;
        };
    };
    responses: never;
    parameters: never;
    requestBodies: never;
    headers: never;
    pathItems: never;
}
export type $defs = Record<string, never>;
export interface operations {
    bulk_edit_objects_create: {
        parameters: {
            query?: {
                /** @description Shows `changed_ids` and `hidden_ids` in the answer */
                changed_ids?: boolean;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["BulkEditObjectsRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["BulkEditObjectsRequest"];
                "multipart/form-data": components["schemas"]["BulkEditObjectsRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BulkEditResult"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    config_list: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ApplicationConfiguration"][];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    config_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ApplicationConfiguration"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    config_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "multipart/form-data": components["schemas"]["ApplicationConfigurationRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ApplicationConfiguration"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    config_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    config_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "multipart/form-data": components["schemas"]["PatchedApplicationConfigurationRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ApplicationConfiguration"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    correspondents_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One or more of name, matching_algorithm, match, document_count, last_correspondence, with commas. A minus in front reverses the order. */
                ordering?: string;
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
                /** @description Shows `last_correspondence` in the list */
                last_correspondence?: boolean;
                /** @description One ID */
                id?: number;
                /** @description Several IDs with commas */
                id__in?: string;
                /** @description The name begins with this text */
                name__istartswith?: string;
                /** @description The name ends with this text */
                name__iendswith?: string;
                /** @description The name contains this text */
                name__icontains?: string;
                /** @description The name is this text */
                name__iexact?: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedCorrespondentList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    correspondents_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["CorrespondentRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["CorrespondentRequest"];
                "multipart/form-data": components["schemas"]["CorrespondentRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Correspondent"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    correspondents_retrieve: {
        parameters: {
            query?: {
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Correspondent"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    correspondents_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["CorrespondentRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["CorrespondentRequest"];
                "multipart/form-data": components["schemas"]["CorrespondentRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Correspondent"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    correspondents_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    correspondents_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedCorrespondentRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedCorrespondentRequest"];
                "multipart/form-data": components["schemas"]["PatchedCorrespondentRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Correspondent"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    custom_fields_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One or more of id, name, data_type, document_count, with commas. A minus in front reverses the order. */
                ordering?: string;
                /** @description One ID */
                id?: number;
                /** @description Several IDs with commas */
                id__in?: string;
                /** @description The name begins with this text */
                name__istartswith?: string;
                /** @description The name ends with this text */
                name__iendswith?: string;
                /** @description The name contains this text */
                name__icontains?: string;
                /** @description The name is this text */
                name__iexact?: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedCustomFieldList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    custom_fields_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["CustomFieldRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["CustomFieldRequest"];
                "multipart/form-data": components["schemas"]["CustomFieldRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CustomField"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    custom_fields_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CustomField"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    custom_fields_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["CustomFieldRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["CustomFieldRequest"];
                "multipart/form-data": components["schemas"]["CustomFieldRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CustomField"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    custom_fields_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    custom_fields_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedCustomFieldRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedCustomFieldRequest"];
                "multipart/form-data": components["schemas"]["PatchedCustomFieldRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CustomField"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    document_types_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One or more of name, matching_algorithm, match, document_count, with commas. A minus in front reverses the order. */
                ordering?: string;
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
                /** @description One ID */
                id?: number;
                /** @description Several IDs with commas */
                id__in?: string;
                /** @description The name begins with this text */
                name__istartswith?: string;
                /** @description The name ends with this text */
                name__iendswith?: string;
                /** @description The name contains this text */
                name__icontains?: string;
                /** @description The name is this text */
                name__iexact?: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedDocumentTypeList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    document_types_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["DocumentTypeRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["DocumentTypeRequest"];
                "multipart/form-data": components["schemas"]["DocumentTypeRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DocumentType"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    document_types_retrieve: {
        parameters: {
            query?: {
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DocumentType"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    document_types_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["DocumentTypeRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["DocumentTypeRequest"];
                "multipart/form-data": components["schemas"]["DocumentTypeRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DocumentType"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    document_types_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    document_types_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedDocumentTypeRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedDocumentTypeRequest"];
                "multipart/form-data": components["schemas"]["PatchedDocumentTypeRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DocumentType"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One or more of id, title, correspondent__name, document_type__name, storage_path__name, created, added, modified, archive_serial_number, num_notes, owner, page_count, custom_field_<id>, with commas. A minus in front reverses the order. */
                ordering?: string;
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
                /** @description Names of fields with commas. The answer has only these fields. */
                fields?: string;
                /** @description Shortens `content` to 550 characters */
                truncate_content?: boolean;
                /** @description One ID */
                id?: number;
                /** @description Several IDs with commas */
                id__in?: string;
                /** @description The title begins with this text */
                title__istartswith?: string;
                /** @description The title ends with this text */
                title__iendswith?: string;
                /** @description The title contains this text */
                title__icontains?: string;
                /** @description The title is this text */
                title__iexact?: string;
                /** @description The name of the first file at its upload begins with this text */
                original_filename__istartswith?: string;
                /** @description The name of the first file at its upload ends with this text */
                original_filename__iendswith?: string;
                /** @description The name of the first file at its upload contains this text */
                original_filename__icontains?: string;
                /** @description The name of the first file at its upload is this text */
                original_filename__iexact?: string;
                /** @description The checksum (SHA-256) of the first file begins with this text */
                checksum__istartswith?: string;
                /** @description The checksum (SHA-256) of the first file ends with this text */
                checksum__iendswith?: string;
                /** @description The checksum (SHA-256) of the first file contains this text */
                checksum__icontains?: string;
                /** @description The checksum (SHA-256) of the first file is this text */
                checksum__iexact?: string;
                /** @description The text of the newest version begins with this text */
                content__istartswith?: string;
                /** @description The text of the newest version ends with this text */
                content__iendswith?: string;
                /** @description The text of the newest version contains this text */
                content__icontains?: string;
                /** @description The text of the newest version is this text */
                content__iexact?: string;
                /** @description The name of the correspondent begins with this text */
                correspondent__name__istartswith?: string;
                /** @description The name of the correspondent ends with this text */
                correspondent__name__iendswith?: string;
                /** @description The name of the correspondent contains this text */
                correspondent__name__icontains?: string;
                /** @description The name of the correspondent is this text */
                correspondent__name__iexact?: string;
                /** @description The name of the document type begins with this text */
                document_type__name__istartswith?: string;
                /** @description The name of the document type ends with this text */
                document_type__name__iendswith?: string;
                /** @description The name of the document type contains this text */
                document_type__name__icontains?: string;
                /** @description The name of the document type is this text */
                document_type__name__iexact?: string;
                /** @description The name of the storage path begins with this text */
                storage_path__name__istartswith?: string;
                /** @description The name of the storage path ends with this text */
                storage_path__name__iendswith?: string;
                /** @description The name of the storage path contains this text */
                storage_path__name__icontains?: string;
                /** @description The name of the storage path is this text */
                storage_path__name__iexact?: string;
                /** @description The name of a tag begins with this text */
                tags__name__istartswith?: string;
                /** @description The name of a tag ends with this text */
                tags__name__iendswith?: string;
                /** @description The name of a tag contains this text */
                tags__name__icontains?: string;
                /** @description The name of a tag is this text */
                tags__name__iexact?: string;
                /** @description Each word is in the title, in the name of the correspondent or in the text. Quotation marks keep words together. */
                search?: string;
                /** @description The title or the text contains this text. Deprecated. */
                title_content?: string;
                /** @description Only documents without a value for correspondent, or only the others */
                correspondent__isnull?: boolean;
                /** @description The ID of the correspondent */
                correspondent__id?: number;
                /** @description The correspondent is one of these IDs with commas */
                correspondent__id__in?: string;
                /** @description The correspondent is none of these IDs with commas, or missing */
                correspondent__id__none?: string;
                /** @description Only documents without a value for document type, or only the others */
                document_type__isnull?: boolean;
                /** @description The ID of the document type */
                document_type__id?: number;
                /** @description The document type is one of these IDs with commas */
                document_type__id__in?: string;
                /** @description The document type is none of these IDs with commas, or missing */
                document_type__id__none?: string;
                /** @description Only documents without a value for storage path, or only the others */
                storage_path__isnull?: boolean;
                /** @description The ID of the storage path */
                storage_path__id?: number;
                /** @description The storage path is one of these IDs with commas */
                storage_path__id__in?: string;
                /** @description The storage path is none of these IDs with commas, or missing */
                storage_path__id__none?: string;
                /** @description Only documents without a value for owner, or only the others */
                owner__isnull?: boolean;
                /** @description The ID of the owner */
                owner__id?: number;
                /** @description The owner is one of these IDs with commas */
                owner__id__in?: string;
                /** @description The owner is none of these IDs with commas, or missing */
                owner__id__none?: string;
                /** @description The ID of a tag */
                tags__id?: number;
                /** @description The document has at least one of these tags, IDs with commas */
                tags__id__in?: string;
                /** @description The document has all of these tags, IDs with commas */
                tags__id__all?: string;
                /** @description The document has none of these tags, IDs with commas */
                tags__id__none?: string;
                /** @description The document has at least one of these custom fields, IDs with commas */
                custom_fields__id__in?: string;
                /** @description The document has all of these custom fields, IDs with commas */
                custom_fields__id__all?: string;
                /** @description The document has none of these custom fields, IDs with commas */
                custom_fields__id__none?: string;
                /** @description Whether the document has a tag */
                is_tagged?: boolean;
                /** @description Whether the document has an inbox tag */
                is_in_inbox?: boolean;
                /** @description Whether the document has a custom field */
                has_custom_fields?: boolean;
                /** @description The name of a custom field, its value or its choice contains this text. Deprecated. */
                custom_fields__icontains?: string;
                /** @description A query for the values of custom fields, as JSON: `[field, operator, value]`, `["AND", [query, ...]]`, `["OR", [query, ...]]` or `["NOT", query]`. The documentation has the operators of each type. */
                custom_field_query?: string;
                /** @description The archive serial number */
                archive_serial_number?: number;
                /** @description Larger than this number */
                archive_serial_number__gt?: number;
                /** @description At least this number */
                archive_serial_number__gte?: number;
                /** @description Smaller than this number */
                archive_serial_number__lt?: number;
                /** @description At most this number */
                archive_serial_number__lte?: number;
                /** @description Only documents without a serial number, or only the others */
                archive_serial_number__isnull?: boolean;
                /** @description The year of the date */
                created__year?: number;
                /** @description The month of the date, from 1 */
                created__month?: number;
                /** @description The day of the month of the date */
                created__day?: number;
                /** @description After this day */
                created__gt?: string;
                /** @description On or after this day */
                created__gte?: string;
                /** @description Before this day */
                created__lt?: string;
                /** @description On or before this day */
                created__lte?: string;
                /** @description After this day */
                created__date__gt?: string;
                /** @description On or after this day */
                created__date__gte?: string;
                /** @description Before this day */
                created__date__lt?: string;
                /** @description On or before this day */
                created__date__lte?: string;
                /** @description The year of the import */
                added__year?: number;
                /** @description The month of the import */
                added__month?: number;
                /** @description The day of the month of the import */
                added__day?: number;
                /** @description After this point in time */
                added__gt?: string;
                /** @description At or after this point in time */
                added__gte?: string;
                /** @description Before this point in time */
                added__lt?: string;
                /** @description At or before this point in time */
                added__lte?: string;
                /** @description After this day */
                added__date__gt?: string;
                /** @description On or after this day */
                added__date__gte?: string;
                /** @description Before this day */
                added__date__lt?: string;
                /** @description On or before this day */
                added__date__lte?: string;
                /** @description The year of the last change */
                modified__year?: number;
                /** @description The month of the last change */
                modified__month?: number;
                /** @description The day of the month of the last change */
                modified__day?: number;
                /** @description After this point in time */
                modified__gt?: string;
                /** @description At or after this point in time */
                modified__gte?: string;
                /** @description Before this point in time */
                modified__lt?: string;
                /** @description At or before this point in time */
                modified__lte?: string;
                /** @description After this day */
                modified__date__gt?: string;
                /** @description On or after this day */
                modified__date__gte?: string;
                /** @description Before this day */
                modified__date__lt?: string;
                /** @description On or before this day */
                modified__date__lte?: string;
                /** @description The type of the first file contains this text, for example `image/` */
                mime_type?: string;
                /** @description Whether another document has the same first file, also one in the trash */
                has_duplicates?: boolean;
                /** @description Comma-separated owner IDs for documents shared with another user or group */
                shared_by__id?: string;
                /** @description The title or the text contains each of these words, also inside of other words. Without `ordering`, the best document of a search is the first one. With `ordering=score`, it is the last one. `score` does not work together with other orders. */
                text?: string;
                /** @description The same as `text`, for the title only */
                title_search?: string;
                /** @description Documents similar to this document or version, best first. Cannot be combined with text, title_search or query. */
                more_like_id?: string;
                /** @description A search in the query language, which has fields, phrases, dates and operators. It can narrow the result of `text` or `title_search`. */
                query?: string;
                /** @description Adds `selection_data`: for each correspondent, tag, document type, storage path and custom field the number of documents on all pages */
                include_selection_data?: boolean;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedDocumentList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                    "text/plain": string;
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_bulk_download_bulk_download: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["BulkDownloadRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["BulkDownloadRequest"];
                "multipart/form-data": components["schemas"]["BulkDownloadRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/zip": string;
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_bulk_edit_bulk_edit: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["BulkEditDocumentsRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["BulkEditDocumentsRequest"];
                "multipart/form-data": components["schemas"]["BulkEditDocumentsRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BulkEditStarted"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_chat_chat: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["ChatStreamingRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["ChatStreamingRequest"];
                "multipart/form-data": components["schemas"]["ChatStreamingRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "text/event-stream": string;
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                    "text/plain": string;
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_counts_counts: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["DocumentCountsRequestRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["DocumentCountsRequestRequest"];
                "multipart/form-data": components["schemas"]["DocumentCountsRequestRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DocumentCounts"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_delete_delete_documents: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["DeleteDocumentsRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BulkEditStarted"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_edit_pdf_edit_pdf: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["EditPdfRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BulkEditStarted"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_email_email_documents: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["EmailDocumentsRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["EmailDocumentsRequest"];
                "multipart/form-data": components["schemas"]["EmailDocumentsRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["EmailSent"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_merge_merge: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["MergeDocumentsRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BulkEditStarted"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_merge_as_versions_merge_as_versions: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["MergeDocumentsAsVersionsRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BulkEditStarted"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_next_asn_next_asn_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": number;
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_post_document_create: {
        parameters: {
            query?: never;
            header?: {
                /** @description A random text of the client for this file, with 1 to 255 visible ASCII characters. The same file with the same key is added only once, so a client can send it again after a lost connection. The same key with another file, or for another document, gets the status 422. */
                "Idempotency-Key"?: string;
            };
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "multipart/form-data": components["schemas"]["PostDocumentRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": string;
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_remove_password_remove_password: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["RemovePdfPasswordRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BulkEditStarted"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_reprocess_reprocess_documents: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["ReprocessDocumentsRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BulkEditStarted"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_rotate_rotate: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["RotateDocumentsRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BulkEditStarted"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_run_zone_ocr_run_zone_ocr_bulk: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["RunZoneOcrBulkRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BulkEditStarted"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_selection_data_selection_data: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["DocumentSelectionRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["DocumentSelectionRequest"];
                "multipart/form-data": components["schemas"]["DocumentSelectionRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SelectionData"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_retrieve: {
        parameters: {
            query?: {
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
                /** @description Names of fields with commas. The answer has only these fields. */
                fields?: string;
                /** @description Shortens `content` to 550 characters */
                truncate_content?: boolean;
                /** @description The ID of the version that `content` and `page_count` belong to */
                version?: number;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Document"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_update: {
        parameters: {
            query?: {
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
                /** @description Names of fields with commas. The answer has only these fields. */
                fields?: string;
                /** @description Shortens `content` to 550 characters */
                truncate_content?: boolean;
                /** @description The ID of the version that `content` and `page_count` belong to */
                version?: number;
                /** @description The `modified` that the client knows. If the document changed since, the answer is 409, and nothing changes. Only Depaper has it. */
                unchanged_since?: string;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["DocumentRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["DocumentRequest"];
                "multipart/form-data": components["schemas"]["DocumentRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Document"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_partial_update: {
        parameters: {
            query?: {
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
                /** @description Names of fields with commas. The answer has only these fields. */
                fields?: string;
                /** @description Shortens `content` to 550 characters */
                truncate_content?: boolean;
                /** @description The ID of the version that `content` and `page_count` belong to */
                version?: number;
                /** @description The `modified` that the client knows. If the document changed since, the answer is 409, and nothing changes. Only Depaper has it. */
                unchanged_since?: string;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedDocumentRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedDocumentRequest"];
                "multipart/form-data": components["schemas"]["PatchedDocumentRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Document"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_ai_suggestions_ai_suggestions_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AISuggestions"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                    "text/plain": string;
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_download_retrieve: {
        parameters: {
            query?: {
                /** @description The ID of a version. Without it, the newest one counts. */
                version?: number;
                /** @description Sends the original, also if there is an archive file */
                original?: boolean;
                /** @description Names the file like the one in the media folder, with its subfolders */
                follow_formatting?: boolean;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "*/*": string;
                };
            };
            /** @description A part of the file */
            206: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "*/*": string;
                };
            };
            /** @description The copy of the client is still current */
            304: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_edit_pdf_edit_file: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["DocumentEditPdfRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BulkEditStarted"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_email_email_document: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["EmailDocumentRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["EmailDocumentRequest"];
                "multipart/form-data": components["schemas"]["EmailDocumentRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["EmailSent"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_history_list: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["LogEntry"][];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_metadata_retrieve: {
        parameters: {
            query?: {
                /** @description The ID of a version. Without it, the newest one counts. */
                version?: number;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Metadata"];
                };
            };
            /** @description The copy of the client is still current */
            304: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_notes_list: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DocumentNote"][];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_notes_create: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["NoteCreateRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["NoteCreateRequest"];
                "multipart/form-data": components["schemas"]["NoteCreateRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DocumentNote"][];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_notes_destroy: {
        parameters: {
            query?: {
                /** @description Required. The ID of the note that goes away */
                id?: number;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DocumentNote"][];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_preview_retrieve: {
        parameters: {
            query?: {
                /** @description The ID of a version. Without it, the newest one counts. */
                version?: number;
                /** @description Sends the original, also if there is an archive file */
                original?: boolean;
                /** @description Names the file like the one in the media folder, with its subfolders */
                follow_formatting?: boolean;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "*/*": string;
                };
            };
            /** @description A part of the file */
            206: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "*/*": string;
                };
            };
            /** @description The copy of the client is still current */
            304: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_remove_password_unlock_file: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["DocumentRemovePdfPasswordRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BulkEditStarted"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_root_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RootDocument"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    "documents_run-zone-ocr_run_zone_ocr": {
        parameters: {
            query?: {
                /** @description The ID of a version. Without it, the newest one counts. */
                version?: number;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["RunZoneOcrRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["RunZoneOcrRequest"];
                "multipart/form-data": components["schemas"]["RunZoneOcrRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ZoneOcrResult"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_share_links_list: {
        parameters: {
            query?: {
                /** @description Adds `link_details`: who made the link, whether it works now, and whether you may delete it. Only Depaper has it. */
                link_details?: boolean;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ShareLink"][];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_share_links_create_create: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["VersionShareLinkCreateRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["VersionShareLinkCreateRequest"];
                "multipart/form-data": components["schemas"]["VersionShareLinkCreateRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ShareLink"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_suggestions_suggestions_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Suggestions"];
                };
            };
            /** @description The copy of the client is still current */
            304: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_thumb_retrieve: {
        parameters: {
            query?: {
                /** @description The ID of a version. Without it, the newest one counts. */
                version?: number;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "*/*": string;
                };
            };
            /** @description A part of the file */
            206: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "*/*": string;
                };
            };
            /** @description The copy of the client is still current */
            304: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_update_version_create: {
        parameters: {
            query?: never;
            header?: {
                /** @description A random text of the client for this file, with 1 to 255 visible ASCII characters. The same file with the same key is added only once, so a client can send it again after a lost connection. The same key with another file, or for another document, gets the status 422. */
                "Idempotency-Key"?: string;
            };
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "multipart/form-data": components["schemas"]["DocumentVersionRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": string;
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_versions_add_create: {
        parameters: {
            query?: never;
            header?: {
                /** @description A random text of the client for this file, with 1 to 255 visible ASCII characters. The same file with the same key is added only once, so a client can send it again after a lost connection. The same key with another file, or for another document, gets the status 422. */
                "Idempotency-Key"?: string;
            };
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "multipart/form-data": components["schemas"]["DocumentVersionRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": string;
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_versions_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
                version_id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DeletedDocumentVersion"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    documents_versions_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
                version_id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedDocumentVersionLabelRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedDocumentVersionLabelRequest"];
                "multipart/form-data": components["schemas"]["PatchedDocumentVersionLabelRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DocumentVersion"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    groups_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One or more of name, with commas. A minus in front reverses the order. */
                ordering?: string;
                /** @description The name begins with this text */
                name__istartswith?: string;
                /** @description The name ends with this text */
                name__iendswith?: string;
                /** @description The name contains this text */
                name__icontains?: string;
                /** @description The name is this text */
                name__iexact?: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedGroupList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    groups_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["GroupRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["GroupRequest"];
                "multipart/form-data": components["schemas"]["GroupRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Group"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    groups_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Group"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    groups_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["GroupRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["GroupRequest"];
                "multipart/form-data": components["schemas"]["GroupRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Group"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    groups_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    groups_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedGroupRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedGroupRequest"];
                "multipart/form-data": components["schemas"]["PatchedGroupRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Group"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    logs_list: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": string[];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    logs_retrieve: {
        parameters: {
            query?: {
                /** @description How many lines from the end. Without it, the whole file */
                limit?: number;
            };
            header?: never;
            path: {
                /** @description The name of a log, for example `paperless` */
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": string[];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    mail_accounts_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedMailAccountList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    mail_accounts_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["MailAccountRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["MailAccountRequest"];
                "multipart/form-data": components["schemas"]["MailAccountRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["MailAccount"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    mail_accounts_test_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["MailAccountTestRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["MailAccountTestRequest"];
                "multipart/form-data": components["schemas"]["MailAccountTestRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["MailAccountTestResult"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                    "text/plain": string;
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    mail_accounts_retrieve: {
        parameters: {
            query?: {
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["MailAccount"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    mail_accounts_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["MailAccountRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["MailAccountRequest"];
                "multipart/form-data": components["schemas"]["MailAccountRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["MailAccount"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    mail_accounts_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    mail_accounts_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedMailAccountRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedMailAccountRequest"];
                "multipart/form-data": components["schemas"]["PatchedMailAccountRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["MailAccount"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    mail_accounts_process_process: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["NothingRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["NothingRequest"];
                "multipart/form-data": components["schemas"]["NothingRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["StartedMailFetch"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    mail_rules_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedMailRuleList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    mail_rules_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["MailRuleRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["MailRuleRequest"];
                "multipart/form-data": components["schemas"]["MailRuleRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["MailRule"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    mail_rules_retrieve: {
        parameters: {
            query?: {
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["MailRule"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    mail_rules_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["MailRuleRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["MailRuleRequest"];
                "multipart/form-data": components["schemas"]["MailRuleRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["MailRule"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    mail_rules_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    mail_rules_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedMailRuleRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedMailRuleRequest"];
                "multipart/form-data": components["schemas"]["PatchedMailRuleRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["MailRule"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    oauth_callback_return: {
        parameters: {
            query?: {
                /** @description The one-time value from the sign-in link */
                state?: string;
                /** @description The authorization code from the mail provider */
                code?: string;
                /** @description The mail scope returned by Google. Microsoft omits it. */
                scope?: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            302: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                    "text/plain": string;
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    ocr_templates_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One or more of name, with commas. A minus in front reverses the order. */
                ordering?: string;
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedOcrTemplateList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    ocr_templates_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["OcrTemplateRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["OcrTemplateRequest"];
                "multipart/form-data": components["schemas"]["OcrTemplateRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["OcrTemplate"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    "ocr_templates_document-page-image_retrieve": {
        parameters: {
            query?: {
                /** @description The ID of a version. Without it, the newest one counts. */
                version?: number;
            };
            header?: never;
            path: {
                doc_id: number;
                page: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "*/*": string;
                };
            };
            /** @description A part of the file */
            206: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "*/*": string;
                };
            };
            /** @description The copy of the client is still current */
            304: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    "ocr_templates_test-zone_create": {
        parameters: {
            query?: {
                /** @description The ID of a version. Without it, the newest one counts. */
                version?: number;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["OcrZoneTestRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["OcrZoneTestRequest"];
                "multipart/form-data": components["schemas"]["OcrZoneTestRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["OcrZoneTestResult"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    ocr_templates_retrieve: {
        parameters: {
            query?: {
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["OcrTemplate"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    ocr_templates_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["OcrTemplateRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["OcrTemplateRequest"];
                "multipart/form-data": components["schemas"]["OcrTemplateRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["OcrTemplate"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    ocr_templates_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    ocr_templates_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedOcrTemplateRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedOcrTemplateRequest"];
                "multipart/form-data": components["schemas"]["PatchedOcrTemplateRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["OcrTemplate"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    processed_mail_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One or more of processed, received, status, with commas. A minus in front reverses the order. */
                ordering?: string;
                /** @description The ID of a mail rule */
                rule?: number;
                /** @description One of `SUCCESS`, `FAILED`, `PROCESSED_WO_CONSUMPTION` */
                status?: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedProcessedMailList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    processed_mail_bulk_delete_bulk_delete: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["DeleteProcessedMailsRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["DeleteProcessedMailsRequest"];
                "multipart/form-data": components["schemas"]["DeleteProcessedMailsRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["DeletedProcessedMails"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    processed_mail_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ProcessedMail"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    profile_retrieve: {
        parameters: {
            query?: {
                /** @description Only these fields, with commas between them. Without `auth_token`, the answer does not have the token. Name `has_auth_token` or `password_sign_in_enabled` explicitly to request it */
                fields?: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Profile"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    profile_partial_update: {
        parameters: {
            query?: {
                /** @description Only these fields, with commas between them. Without `auth_token`, the answer does not have the token. Name `has_auth_token` or `password_sign_in_enabled` explicitly to request it */
                fields?: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedProfileInputRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedProfileInputRequest"];
                "multipart/form-data": components["schemas"]["PatchedProfileInputRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Profile"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    profile_disconnect_social_account_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["LinkedAccountIdRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["LinkedAccountIdRequest"];
                "multipart/form-data": components["schemas"]["LinkedAccountIdRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": number;
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    profile_generate_auth_token_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["NothingRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["NothingRequest"];
                "multipart/form-data": components["schemas"]["NothingRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": string;
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    profile_social_account_providers_list: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["IdentityProvider"][];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    profile_totp_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["NewAuthenticatorApp"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    profile_totp_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["AuthenticatorAppRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["AuthenticatorAppRequest"];
                "multipart/form-data": components["schemas"]["AuthenticatorAppRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AuthenticatorAppResult"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    profile_totp_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": boolean;
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    release_notes_retrieve: {
        parameters: {
            query?: {
                /** @description Through this release. Defaults to the installed version */
                until?: string;
                /** @description After this release. Omit for only the release at until */
                since?: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ReleaseNotes"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    remote_version_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RemoteVersion"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    saved_views_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One or more of name, with commas. A minus in front reverses the order. */
                ordering?: string;
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedSavedViewList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    saved_views_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["SavedViewRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["SavedViewRequest"];
                "multipart/form-data": components["schemas"]["SavedViewRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SavedView"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    saved_views_retrieve: {
        parameters: {
            query?: {
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SavedView"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    saved_views_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["SavedViewRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["SavedViewRequest"];
                "multipart/form-data": components["schemas"]["SavedViewRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SavedView"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    saved_views_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    saved_views_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedSavedViewRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedSavedViewRequest"];
                "multipart/form-data": components["schemas"]["PatchedSavedViewRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SavedView"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    search_search: {
        parameters: {
            query?: {
                /** @description Three to 4,096 characters to find */
                query?: string;
                /** @description Search only document titles and object names */
                db_only?: boolean;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["GlobalSearch"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                    "text/plain": string;
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    search_autocomplete_autocomplete: {
        parameters: {
            query?: {
                /** @description The start of a word */
                term?: string;
                /** @description How many words, 10 by default and at most 1,000 */
                limit?: number;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": string[];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                    "text/plain": string;
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    share_link_bundles_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One or more of created, expiration, status, with commas. A minus in front reverses the order. */
                ordering?: string;
                /** @description Adds `bundle_details`: who made the link, whether it works now, and whether you may delete it. Only Depaper has it. */
                bundle_details?: boolean;
                /** @description The year of the creation */
                created__year?: number;
                /** @description The month of the creation */
                created__month?: number;
                /** @description The day of the month of the creation */
                created__day?: number;
                /** @description After this point in time */
                created__gt?: string;
                /** @description At or after this point in time */
                created__gte?: string;
                /** @description Before this point in time */
                created__lt?: string;
                /** @description At or before this point in time */
                created__lte?: string;
                /** @description After this day */
                created__date__gt?: string;
                /** @description On or after this day */
                created__date__gte?: string;
                /** @description Before this day */
                created__date__lt?: string;
                /** @description On or before this day */
                created__date__lte?: string;
                /** @description The year of the end */
                expiration__year?: number;
                /** @description The month of the end */
                expiration__month?: number;
                /** @description The day of the month of the end */
                expiration__day?: number;
                /** @description After this point in time */
                expiration__gt?: string;
                /** @description At or after this point in time */
                expiration__gte?: string;
                /** @description Before this point in time */
                expiration__lt?: string;
                /** @description At or before this point in time */
                expiration__lte?: string;
                /** @description After this day */
                expiration__date__gt?: string;
                /** @description On or after this day */
                expiration__date__gte?: string;
                /** @description Before this day */
                expiration__date__lt?: string;
                /** @description On or before this day */
                expiration__date__lte?: string;
                /** @description What the server has done for the ZIP file */
                status?: ("failed" | "pending" | "processing" | "ready")[];
                /** @description Bundles with one of these documents, with commas */
                documents?: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedShareLinkBundleList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    share_link_bundles_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["ShareLinkBundleCreateRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["ShareLinkBundleCreateRequest"];
                "multipart/form-data": components["schemas"]["ShareLinkBundleCreateRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ShareLinkBundle"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    share_link_bundles_retrieve: {
        parameters: {
            query?: {
                /** @description Adds `bundle_details`: who made the link, whether it works now, and whether you may delete it. Only Depaper has it. */
                bundle_details?: boolean;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ShareLinkBundle"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    share_link_bundles_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    share_link_bundles_rebuild_rebuild_create: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["NothingRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["NothingRequest"];
                "multipart/form-data": components["schemas"]["NothingRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ShareLinkBundle"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    share_links_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One or more of created, expiration, document__title, with commas. A minus in front reverses the order. */
                ordering?: string;
                /** @description Adds `link_details`: who made the link, whether it works now, and whether you may delete it. Only Depaper has it. */
                link_details?: boolean;
                /** @description The year of the creation */
                created__year?: number;
                /** @description The month of the creation */
                created__month?: number;
                /** @description The day of the month of the creation */
                created__day?: number;
                /** @description After this point in time */
                created__gt?: string;
                /** @description At or after this point in time */
                created__gte?: string;
                /** @description Before this point in time */
                created__lt?: string;
                /** @description At or before this point in time */
                created__lte?: string;
                /** @description After this day */
                created__date__gt?: string;
                /** @description On or after this day */
                created__date__gte?: string;
                /** @description Before this day */
                created__date__lt?: string;
                /** @description On or before this day */
                created__date__lte?: string;
                /** @description The year of the end */
                expiration__year?: number;
                /** @description The month of the end */
                expiration__month?: number;
                /** @description The day of the month of the end */
                expiration__day?: number;
                /** @description After this point in time */
                expiration__gt?: string;
                /** @description At or after this point in time */
                expiration__gte?: string;
                /** @description Before this point in time */
                expiration__lt?: string;
                /** @description At or before this point in time */
                expiration__lte?: string;
                /** @description After this day */
                expiration__date__gt?: string;
                /** @description On or after this day */
                expiration__date__gte?: string;
                /** @description Before this day */
                expiration__date__lt?: string;
                /** @description On or before this day */
                expiration__date__lte?: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedShareLinkList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    share_links_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["ShareLinkCreateRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["ShareLinkCreateRequest"];
                "multipart/form-data": components["schemas"]["ShareLinkCreateRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ShareLink"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    share_links_retrieve: {
        parameters: {
            query?: {
                /** @description Adds `link_details`: who made the link, whether it works now, and whether you may delete it. Only Depaper has it. */
                link_details?: boolean;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["ShareLink"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    share_links_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    statistics_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Statistics"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    status_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["SystemStatus"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    storage_paths_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One or more of name, path, matching_algorithm, match, document_count, with commas. A minus in front reverses the order. */
                ordering?: string;
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
                /** @description One ID */
                id?: number;
                /** @description Several IDs with commas */
                id__in?: string;
                /** @description The name begins with this text */
                name__istartswith?: string;
                /** @description The name ends with this text */
                name__iendswith?: string;
                /** @description The name contains this text */
                name__icontains?: string;
                /** @description The name is this text */
                name__iexact?: string;
                /** @description The name begins with this text */
                path__istartswith?: string;
                /** @description The name ends with this text */
                path__iendswith?: string;
                /** @description The name contains this text */
                path__icontains?: string;
                /** @description The name is this text */
                path__iexact?: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedStoragePathList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    storage_paths_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["StoragePathRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["StoragePathRequest"];
                "multipart/form-data": components["schemas"]["StoragePathRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["StoragePath"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    storage_paths_test_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["StoragePathTestRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["StoragePathTestRequest"];
                "multipart/form-data": components["schemas"]["StoragePathTestRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["StoragePathTestResult"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    storage_paths_retrieve: {
        parameters: {
            query?: {
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["StoragePath"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    storage_paths_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["StoragePathRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["StoragePathRequest"];
                "multipart/form-data": components["schemas"]["StoragePathRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["StoragePath"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    storage_paths_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    storage_paths_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedStoragePathRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedStoragePathRequest"];
                "multipart/form-data": components["schemas"]["PatchedStoragePathRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["StoragePath"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    tags_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One or more of name, color, matching_algorithm, match, document_count, with commas. A minus in front reverses the order. */
                ordering?: string;
                /** @description Only the found objects without another found one above them. The others are in `children`, so each object is in the list once */
                is_top?: boolean;
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
                /** @description One ID */
                id?: number;
                /** @description Several IDs with commas */
                id__in?: string;
                /** @description The name begins with this text */
                name__istartswith?: string;
                /** @description The name ends with this text */
                name__iendswith?: string;
                /** @description The name contains this text */
                name__icontains?: string;
                /** @description The name is this text */
                name__iexact?: string;
                /** @description Only tags without a parent, or only the others */
                is_root?: boolean;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedTagList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    tags_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["TagRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["TagRequest"];
                "multipart/form-data": components["schemas"]["TagRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Tag"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    tags_retrieve: {
        parameters: {
            query?: {
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
            };
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Tag"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    tags_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["TagRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["TagRequest"];
                "multipart/form-data": components["schemas"]["TagRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Tag"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    tags_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    tags_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedTagRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedTagRequest"];
                "multipart/form-data": components["schemas"]["PatchedTagRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Tag"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    tasks_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One or more of date_created, date_done, status, task_type, duration_seconds, wait_time_seconds, with commas. A minus in front reverses the order. */
                ordering?: string;
                /** @description The number from an upload */
                task_id?: string;
                /** @description The request that started the readings, one current attempt per document */
                parent_task_id?: string;
                /** @description What the task does */
                task_type?: ("apply_ai_suggestions" | "build_share_link" | "bulk_delete" | "bulk_restore" | "bulk_update" | "check_workflows" | "consume_file" | "empty_trash" | "index_optimize" | "llm_index" | "mail_fetch" | "reprocess_document" | "sanity_check" | "train_classifier")[];
                /** @description What started the task */
                trigger_source?: ("api_upload" | "email_consume" | "folder_consume" | "manual" | "scheduled" | "system" | "web_ui")[];
                /** @description Whether a user has seen the result */
                acknowledged?: boolean;
                /** @description The ID of a user */
                owner?: number;
                /** @description Added at this time or later */
                date_created_after?: string;
                /** @description Added at this time or earlier */
                date_created_before?: string;
                /** @description Ended at this time or earlier. Only Depaper has it */
                date_done_before?: string;
                /** @description A part of the file name, or of the words for the kind and for the trigger */
                name?: string;
                /** @description A part of the message, or the ID of the document */
                result?: string;
                /** @description What the task does, in version 9 */
                task_name?: string;
                /** @description What started the task, in version 9 */
                type?: ("auto_task" | "manual_task" | "scheduled_task")[];
                /** @description The status */
                status?: ("FAILURE" | "PENDING" | "REVOKED" | "STARTED" | "SUCCESS" | "failure" | "pending" | "revoked" | "started" | "success")[];
                /** @description Whether the task has ended, with or without success */
                is_complete?: boolean;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedTaskList"] | components["schemas"]["TaskOfVersion9"][];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    tasks_acknowledge_acknowledge: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["AcknowledgeTasksRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["AcknowledgeTasksRequest"];
                "multipart/form-data": components["schemas"]["AcknowledgeTasksRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["AcknowledgedTasks"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    tasks_active_active_list: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Task2"][] | components["schemas"]["TaskOfVersion9"][];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    tasks_cancel_cancel: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["CancelTasksRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["CancelTasksRequest"];
                "multipart/form-data": components["schemas"]["CancelTasksRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CanceledTasks"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    tasks_run_run: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["StartTaskRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["StartTaskRequest"];
                "multipart/form-data": components["schemas"]["StartTaskRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["StartedTask"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    tasks_status_counts_status_counts: {
        parameters: {
            query?: {
                /** @description The number from an upload */
                task_id?: string;
                /** @description The request that started the readings, one current attempt per document */
                parent_task_id?: string;
                /** @description What the task does */
                task_type?: ("apply_ai_suggestions" | "build_share_link" | "bulk_delete" | "bulk_restore" | "bulk_update" | "check_workflows" | "consume_file" | "empty_trash" | "index_optimize" | "llm_index" | "mail_fetch" | "reprocess_document" | "sanity_check" | "train_classifier")[];
                /** @description What started the task */
                trigger_source?: ("api_upload" | "email_consume" | "folder_consume" | "manual" | "scheduled" | "system" | "web_ui")[];
                /** @description Whether a user has seen the result */
                acknowledged?: boolean;
                /** @description The ID of a user */
                owner?: number;
                /** @description Added at this time or later */
                date_created_after?: string;
                /** @description Added at this time or earlier */
                date_created_before?: string;
                /** @description Ended at this time or earlier. Only Depaper has it */
                date_done_before?: string;
                /** @description A part of the file name, or of the words for the kind and for the trigger */
                name?: string;
                /** @description A part of the message, or the ID of the document */
                result?: string;
                /** @description What the task does, in version 9 */
                task_name?: string;
                /** @description What started the task, in version 9 */
                type?: ("auto_task" | "manual_task" | "scheduled_task")[];
                /** @description Shows `task_types` and `trigger_sources` in the answer */
                with_choices?: boolean;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskCounts"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    tasks_summary_summary_list: {
        parameters: {
            query?: {
                /** @description How far back the tasks go, from 1 to 365 days. The default is 30 */
                days?: number;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TaskSummary"][];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    tasks_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Task"] | components["schemas"]["TaskOfVersion9"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    tasks_original_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "*/*": string;
                };
            };
            /** @description A part of the file */
            206: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "*/*": string;
                };
            };
            /** @description The copy of the client is still current */
            304: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    token_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["TokenRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["TokenRequest"];
                "multipart/form-data": components["schemas"]["TokenRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Token"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    trash_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Entries on one page, 25 without it */
                page_size?: number;
                /** @description One or more of deleted_at, with commas. A minus in front reverses the order. Without it, the newest document comes first. */
                ordering?: string;
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Adds `user_access`. Only Depaper has it. */
                user_access?: boolean;
                /** @description Names of fields with commas. The answer has only these fields. */
                fields?: string;
                /** @description Shortens `content` to 550 characters */
                truncate_content?: boolean;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedDocumentList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    trash_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["TrashRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["TrashRequest"];
                "multipart/form-data": components["schemas"]["TrashRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["TrashResult"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    trash_restore_start_restore: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["RestoreFromTrashRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["RestoreFromTrashRequest"];
                "multipart/form-data": components["schemas"]["RestoreFromTrashRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["StartedRestore"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    trash_restore_restore_status: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RestoreStatus"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    ui_settings_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["UiSettings"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    ui_settings_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["UiSettingsRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["UiSettingsRequest"];
                "multipart/form-data": components["schemas"]["UiSettingsRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Saved"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    ui_settings_first_visit_first_visit: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["NothingRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["NothingRequest"];
                "multipart/form-data": components["schemas"]["NothingRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Saved"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    users_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One or more of username, with commas. A minus in front reverses the order. */
                ordering?: string;
                /** @description The name begins with this text */
                username__istartswith?: string;
                /** @description The name ends with this text */
                username__iendswith?: string;
                /** @description The name contains this text */
                username__icontains?: string;
                /** @description The name is this text */
                username__iexact?: string;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedUserList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    users_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["UserRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["UserRequest"];
                "multipart/form-data": components["schemas"]["UserRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["User"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    users_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["User"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    users_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["UserRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["UserRequest"];
                "multipart/form-data": components["schemas"]["UserRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["User"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    users_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    users_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedUserRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedUserRequest"];
                "multipart/form-data": components["schemas"]["PatchedUserRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["User"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    users_deactivate_totp_create: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["NothingRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["NothingRequest"];
                "multipart/form-data": components["schemas"]["NothingRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": boolean;
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflow_actions_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedWorkflowActionList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflow_actions_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["WorkflowActionRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["WorkflowActionRequest"];
                "multipart/form-data": components["schemas"]["WorkflowActionRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkflowAction"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflow_actions_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkflowAction"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflow_actions_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["WorkflowActionRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["WorkflowActionRequest"];
                "multipart/form-data": components["schemas"]["WorkflowActionRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkflowAction"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflow_actions_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflow_actions_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedWorkflowActionRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedWorkflowActionRequest"];
                "multipart/form-data": components["schemas"]["PatchedWorkflowActionRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkflowAction"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflow_triggers_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedWorkflowTriggerList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflow_triggers_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["WorkflowTriggerRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["WorkflowTriggerRequest"];
                "multipart/form-data": components["schemas"]["WorkflowTriggerRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkflowTrigger"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflow_triggers_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkflowTrigger"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflow_triggers_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["WorkflowTriggerRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["WorkflowTriggerRequest"];
                "multipart/form-data": components["schemas"]["WorkflowTriggerRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkflowTrigger"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflow_triggers_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflow_triggers_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedWorkflowTriggerRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedWorkflowTriggerRequest"];
                "multipart/form-data": components["schemas"]["PatchedWorkflowTriggerRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkflowTrigger"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflows_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One ID */
                id?: number;
                /** @description Several IDs with commas */
                id__in?: string;
                /** @description Whether it is turned on */
                enabled?: boolean;
                /** @description The number of an event, for workflows with a trigger for it */
                trigger_type?: number;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["PaginatedWorkflowList"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflows_create: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["WorkflowRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["WorkflowRequest"];
                "multipart/form-data": components["schemas"]["WorkflowRequest"];
            };
        };
        responses: {
            /** @description Success */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Workflow"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflows_schedule_preview_preview: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["WorkflowSchedulePreviewRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["WorkflowSchedulePreviewRequest"];
                "multipart/form-data": components["schemas"]["WorkflowSchedulePreviewRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["WorkflowSchedulePreview"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflows_retrieve: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Workflow"];
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflows_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["WorkflowRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["WorkflowRequest"];
                "multipart/form-data": components["schemas"]["WorkflowRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Workflow"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflows_destroy: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Success */
            204: {
                headers: {
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
    workflows_partial_update: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: number;
            };
            cookie?: never;
        };
        requestBody?: {
            content: {
                "application/json": components["schemas"]["PatchedWorkflowRequest"];
                "application/x-www-form-urlencoded": components["schemas"]["PatchedWorkflowRequest"];
                "multipart/form-data": components["schemas"]["PatchedWorkflowRequest"];
            };
        };
        responses: {
            /** @description Success */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Workflow"] | {
                        id: number;
                    };
                };
            };
            /** @description The request has no success */
            "4XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
            /** @description The request has no success */
            "5XX": {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Problem"];
                };
            };
        };
    };
}
