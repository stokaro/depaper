// Written by `pnpm generate` from the files in api/. Do not edit.

export interface paths {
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
    "/api/documents/post_document/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post: {
            parameters: {
                query?: never;
                header?: never;
                path?: never;
                cookie?: never;
            };
            requestBody: {
                content: {
                    "multipart/form-data": {
                        /** Format: binary */
                        document: string;
                        from_webui?: boolean;
                    };
                };
            };
            responses: {
                /** @description The ID of the task */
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
            };
        };
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/api/tasks/": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get: {
            parameters: {
                query?: {
                    task_id?: string;
                    task_type?: string;
                    owner?: number;
                    ordering?: string;
                    page_size?: number;
                };
                header?: never;
                path?: never;
                cookie?: never;
            };
            requestBody?: never;
            responses: {
                /** @description One page of tasks */
                200: {
                    headers: {
                        [name: string]: unknown;
                    };
                    content: {
                        "application/json": components["schemas"]["PaginatedTaskList"];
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
            };
        };
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
}
export type webhooks = Record<string, never>;
export interface components {
    schemas: {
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
            /** @description Missing with `full_perms` */
            user_can_change?: boolean;
        };
        CorrespondentRequest: {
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
        Document: {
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
             * @description Other documents with the same file, also in the trash. Always empty in a
             *     list.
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
             * @description Null, because only main documents have an address
             */
            root_document: number | null;
            /** Format: int64 */
            storage_path: number | null;
            tags: number[];
            title: string;
            /** @description Missing with `full_perms` */
            user_can_change?: boolean;
            /** @description The newest one first */
            versions: components["schemas"]["DocumentVersion"][];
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
                value?: unknown;
            }[];
            document_type: number | null;
            owner?: number | null;
            remove_inbox_tags?: boolean | null;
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
            /** @description Missing with `full_perms` */
            user_can_change?: boolean;
        };
        DocumentTypeRequest: {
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
            /** Format: int64 */
            id: number;
            /** @description Whether it is the first file. It has the ID of the document. */
            is_root: boolean;
            /**
             * Format: int32
             * @description Null for the first file
             */
            version_index: number | null;
            version_label: string | null;
        };
        DuplicateDocument: {
            /** Format: date-time */
            deleted_at: string | null;
            /** Format: int64 */
            id: number;
            title: string;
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
        PaginatedDocumentList: {
            /** @description The IDs of all pages, in version 9 only */
            all?: number[];
            count: number;
            /** Format: uri */
            next: string | null;
            /** Format: uri */
            previous: string | null;
            results: components["schemas"]["Document"][];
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
        PatchedCorrespondentRequest: {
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
                value?: unknown;
            }[];
            document_type?: number | null;
            owner?: number | null;
            remove_inbox_tags?: boolean | null;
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
        PatchedGroupRequest: {
            name?: string;
            permissions?: string[];
        };
        PatchedTagRequest: {
            color?: string;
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
        /** @description `detail` has the reason as a text. A wrong request has one key for each wrong field, with a list of texts. */
        Problem: {
            [key: string]: unknown;
        };
        RootDocument: {
            /** Format: int64 */
            root_id: number;
        };
        Saved: {
            success: boolean;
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
            /** @description Missing with `full_perms` */
            user_can_change?: boolean;
        };
        TagRequest: {
            color?: string;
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
        Token: {
            token: string;
        };
        TokenRequest: {
            code?: string;
            password: string;
            username: string;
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
        PaginatedTaskList: {
            count: number;
            next: string | null;
            previous: string | null;
            results: components["schemas"]["Task"][];
        };
        Task: {
            id: number;
            task_id: string;
            /** @enum {string} */
            status: "pending" | "started" | "success" | "failure" | "revoked";
            input_data: {
                filename?: string;
            };
            result_data: {
                document_id?: number;
                reason?: string;
                duplicate_of?: number;
                duplicate_in_trash?: boolean;
                error_message?: string;
            } | null;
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
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
                /** @description Names of fields with commas. The answer has only these fields. */
                fields?: string;
                /** @description Shortens `content` to 550 characters */
                truncate_content?: boolean;
                ordering?: string;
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
    documents_retrieve: {
        parameters: {
            query?: {
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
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
    tags_list: {
        parameters: {
            query?: {
                /** @description A number from 1, or `last` */
                page?: string;
                /** @description Objects on one page, 25 without it */
                page_size?: number;
                /** @description One or more of name, color, matching_algorithm, match, document_count, with commas. A minus in front reverses the order. */
                ordering?: string;
                /** @description Shows `permissions` in place of `user_can_change` */
                full_perms?: boolean;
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
}
