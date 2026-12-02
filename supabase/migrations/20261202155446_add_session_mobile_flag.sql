-- Aggiunge il flag booleano `mobile` a `public.sessions` (vero se la sessione è stata
-- creata sull'app mobile) e aggiorna `sync_push_v1` / `sync_pull_v1` per sincronizzarlo,
-- conservando la retrocompatibilità con i client più vecchi che non inviano il campo.

ALTER TABLE public.sessions
    ADD COLUMN IF NOT EXISTS mobile boolean NOT NULL DEFAULT false;

-- Migrazione una tantum delle sessioni mobile già salvate sul cloud prima di questa colonna.
UPDATE public.sessions
SET mobile = true,
    server_seq = nextval('public.sync_seq')
WHERE deleted_at IS NULL
  AND kind = 'normal'
  AND (name = 'mobile' OR name LIKE '% mobile')
  AND mobile = false;

CREATE OR REPLACE FUNCTION public.sync_push_v1(p_payload jsonb)
RETURNS jsonb
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_uid          uuid := auth.uid();
    v_session_id   text := auth.jwt() ->> 'session_id';
    v_now_ms       bigint := (extract(epoch FROM clock_timestamp()) * 1000)::bigint;
    v_max_ts       bigint := v_now_ms + 60000; -- margine 60 s contro orologi client nel futuro
    v_min_version  text;
    v_sessions     jsonb := COALESCE(p_payload->'sessions', '[]'::jsonb);
    v_solves       jsonb := COALESCE(p_payload->'solves', '[]'::jsonb);
    v_settings     jsonb := COALESCE(p_payload->'settings', '[]'::jsonb);
    v_goals        jsonb := COALESCE(p_payload->'goals', '[]'::jsonb);
    v_competitions jsonb := COALESCE(p_payload->'competitions', '[]'::jsonb);
    v_profile      jsonb := p_payload->'profile';
    v_avatar       jsonb := p_payload->'avatar';
    v_n_sessions   integer := 0;
    v_n_solves     integer := 0;
    v_n_settings   integer := 0;
    v_n_goals      integer := 0;
    v_n_comps      integer := 0;
    v_p_applied    boolean := false;
    v_a_applied    boolean := false;
    v_row_count    integer := 0;
BEGIN
    IF v_uid IS NULL THEN
        RAISE EXCEPTION 'unauthorized' USING ERRCODE = 'PT401';
    END IF;

    IF NOT EXISTS (SELECT 1 FROM auth.users WHERE id = v_uid AND deleted_at IS NULL) THEN
        RAISE EXCEPTION 'account_deleted' USING ERRCODE = 'PT401';
    END IF;

    IF v_session_id IS NOT NULL
       AND v_session_id ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
       AND NOT EXISTS (
           SELECT 1 FROM auth.sessions
           WHERE id = v_session_id::uuid
             AND user_id = v_uid
             AND (not_after IS NULL OR not_after > now())
       ) THEN
        RAISE EXCEPTION 'unauthorized' USING ERRCODE = 'PT401';
    END IF;

    IF jsonb_typeof(v_sessions) <> 'array'
       OR jsonb_typeof(v_solves) <> 'array'
       OR jsonb_typeof(v_settings) <> 'array'
       OR jsonb_typeof(v_goals) <> 'array'
       OR jsonb_typeof(v_competitions) <> 'array' THEN
        RAISE EXCEPTION 'invalid payload arrays' USING ERRCODE = '22023';
    END IF;

    IF jsonb_array_length(v_sessions) > 1000
       OR jsonb_array_length(v_solves) > 1000
       OR jsonb_array_length(v_settings) > 500
       OR jsonb_array_length(v_goals) > 500
       OR jsonb_array_length(v_competitions) > 500 THEN
        RAISE EXCEPTION 'batch too large' USING ERRCODE = '22023';
    END IF;

    PERFORM pg_advisory_xact_lock(hashtextextended(v_uid::text, 0));

    -- 1. Sessioni (sempre prima delle solve per rispettare la chiave esterna)
    IF jsonb_array_length(v_sessions) > 0 THEN
        INSERT INTO public.sessions (
            user_id, id, name, event, kind, training_set, training_cases,
            position, created, used, updated_at, deleted_at, mobile, server_seq
        )
        SELECT
            v_uid,
            (item->>'id')::uuid,
            CASE WHEN item->>'deleted_at' IS NULL THEN COALESCE(item->>'name', '') ELSE '' END,
            COALESCE(item->>'event', '333'),
            COALESCE(item->>'kind', 'normal'),
            COALESCE(item->>'training_set', ''),
            CASE WHEN item->>'deleted_at' IS NULL THEN COALESCE(item->'training_cases', '[]'::jsonb) ELSE '[]'::jsonb END,
            COALESCE((item->>'position')::integer, 0),
            COALESCE((item->>'created')::bigint, 0),
            COALESCE((item->>'used')::bigint, 0),
            LEAST(COALESCE((item->>'updated_at')::bigint, 0), v_max_ts),
            CASE WHEN item->>'deleted_at' IS NULL THEN NULL ELSE LEAST((item->>'deleted_at')::bigint, v_max_ts) END,
            COALESCE((item->>'mobile')::boolean, false),
            nextval('public.sync_seq')
        FROM jsonb_array_elements(v_sessions) AS item
        ON CONFLICT (user_id, id) DO UPDATE SET
            name           = CASE WHEN EXCLUDED.deleted_at IS NOT NULL THEN '' ELSE EXCLUDED.name END,
            event          = EXCLUDED.event,
            kind           = EXCLUDED.kind,
            training_set   = EXCLUDED.training_set,
            training_cases = CASE WHEN EXCLUDED.deleted_at IS NOT NULL THEN '[]'::jsonb ELSE EXCLUDED.training_cases END,
            position       = EXCLUDED.position,
            created        = EXCLUDED.created,
            used           = EXCLUDED.used,
            updated_at     = EXCLUDED.updated_at,
            deleted_at     = EXCLUDED.deleted_at,
            -- L'origine mobile non si perde se un client più vecchio invia la sessione senza il campo.
            mobile         = (public.sessions.mobile OR EXCLUDED.mobile),
            server_seq     = nextval('public.sync_seq')
        WHERE
            EXCLUDED.updated_at > public.sessions.updated_at
            OR (
                EXCLUDED.updated_at = public.sessions.updated_at
                AND EXCLUDED.deleted_at IS NOT NULL
                AND public.sessions.deleted_at IS NULL
            );
        GET DIAGNOSTICS v_n_sessions = ROW_COUNT;
    END IF;

    -- 2. Solve
    IF jsonb_array_length(v_solves) > 0 THEN
        INSERT INTO public.solves (
            user_id, id, session_id, ord, raw, penalty, scramble,
            date, comment, case_id, recon, updated_at, deleted_at, server_seq
        )
        SELECT
            v_uid,
            (item->>'id')::uuid,
            (item->>'session_id')::uuid,
            COALESCE((item->>'ord')::bigint, 0),
            CASE WHEN item->>'deleted_at' IS NULL THEN COALESCE((item->>'raw')::bigint, 0) ELSE 0 END,
            COALESCE((item->>'penalty')::smallint, 0),
            CASE WHEN item->>'deleted_at' IS NULL THEN COALESCE(item->>'scramble', '') ELSE '' END,
            COALESCE((item->>'date')::bigint, 0),
            CASE WHEN item->>'deleted_at' IS NULL THEN COALESCE(item->>'comment', '') ELSE '' END,
            CASE WHEN item->>'deleted_at' IS NULL THEN COALESCE(item->>'case_id', '') ELSE '' END,
            CASE WHEN item->>'deleted_at' IS NULL THEN COALESCE(item->>'recon', '') ELSE '' END,
            LEAST(COALESCE((item->>'updated_at')::bigint, 0), v_max_ts),
            CASE WHEN item->>'deleted_at' IS NULL THEN NULL ELSE LEAST((item->>'deleted_at')::bigint, v_max_ts) END,
            nextval('public.sync_seq')
        FROM jsonb_array_elements(v_solves) AS item
        ON CONFLICT (user_id, id) DO UPDATE SET
            session_id = EXCLUDED.session_id,
            ord        = EXCLUDED.ord,
            raw        = CASE WHEN EXCLUDED.deleted_at IS NOT NULL THEN 0 ELSE EXCLUDED.raw END,
            penalty    = EXCLUDED.penalty,
            scramble   = CASE WHEN EXCLUDED.deleted_at IS NOT NULL THEN '' ELSE EXCLUDED.scramble END,
            date       = EXCLUDED.date,
            comment    = CASE WHEN EXCLUDED.deleted_at IS NOT NULL THEN '' ELSE EXCLUDED.comment END,
            case_id    = CASE WHEN EXCLUDED.deleted_at IS NOT NULL THEN '' ELSE EXCLUDED.case_id END,
            recon      = CASE WHEN EXCLUDED.deleted_at IS NOT NULL THEN '' ELSE EXCLUDED.recon END,
            updated_at = EXCLUDED.updated_at,
            deleted_at = EXCLUDED.deleted_at,
            server_seq = nextval('public.sync_seq')
        WHERE
            EXCLUDED.updated_at > public.solves.updated_at
            OR (
                EXCLUDED.updated_at = public.solves.updated_at
                AND EXCLUDED.deleted_at IS NOT NULL
                AND public.solves.deleted_at IS NULL
            );
        GET DIAGNOSTICS v_n_solves = ROW_COUNT;
    END IF;

    -- 3. Impostazioni (una riga per chiave)
    IF jsonb_array_length(v_settings) > 0 THEN
        INSERT INTO public.user_settings (user_id, key, value, updated_at, server_seq)
        SELECT
            v_uid,
            item->>'key',
            COALESCE(item->'value', 'null'::jsonb),
            LEAST(COALESCE((item->>'updated_at')::bigint, 0), v_max_ts),
            nextval('public.sync_seq')
        FROM jsonb_array_elements(v_settings) AS item
        WHERE item->>'key' IS NOT NULL AND item->>'key' <> ''
        ON CONFLICT (user_id, key) DO UPDATE SET
            value      = EXCLUDED.value,
            updated_at = EXCLUDED.updated_at,
            server_seq = nextval('public.sync_seq')
        WHERE EXCLUDED.updated_at > public.user_settings.updated_at;
        GET DIAGNOSTICS v_n_settings = ROW_COUNT;
    END IF;

    -- 4. Obiettivi
    IF jsonb_array_length(v_goals) > 0 THEN
        INSERT INTO public.goals (user_id, id, data, updated_at, deleted_at, server_seq)
        SELECT
            v_uid,
            (item->>'id')::uuid,
            COALESCE(item->'data', '{}'::jsonb),
            LEAST(COALESCE((item->>'updated_at')::bigint, 0), v_max_ts),
            CASE WHEN item->>'deleted_at' IS NULL THEN NULL ELSE LEAST((item->>'deleted_at')::bigint, v_max_ts) END,
            nextval('public.sync_seq')
        FROM jsonb_array_elements(v_goals) AS item
        ON CONFLICT (user_id, id) DO UPDATE SET
            data       = EXCLUDED.data,
            updated_at = EXCLUDED.updated_at,
            deleted_at = EXCLUDED.deleted_at,
            server_seq = nextval('public.sync_seq')
        WHERE
            EXCLUDED.updated_at > public.goals.updated_at
            OR (
                EXCLUDED.updated_at = public.goals.updated_at
                AND EXCLUDED.deleted_at IS NOT NULL
                AND public.goals.deleted_at IS NULL
            );
        GET DIAGNOSTICS v_n_goals = ROW_COUNT;
    END IF;

    -- 5. Gare WCA
    IF jsonb_array_length(v_competitions) > 0 THEN
        INSERT INTO public.competitions (user_id, id, data, updated_at, deleted_at, server_seq)
        SELECT
            v_uid,
            (item->>'id')::uuid,
            COALESCE(item->'data', '{}'::jsonb),
            LEAST(COALESCE((item->>'updated_at')::bigint, 0), v_max_ts),
            CASE WHEN item->>'deleted_at' IS NULL THEN NULL ELSE LEAST((item->>'deleted_at')::bigint, v_max_ts) END,
            nextval('public.sync_seq')
        FROM jsonb_array_elements(v_competitions) AS item
        ON CONFLICT (user_id, id) DO UPDATE SET
            data       = EXCLUDED.data,
            updated_at = EXCLUDED.updated_at,
            deleted_at = EXCLUDED.deleted_at,
            server_seq = nextval('public.sync_seq')
        WHERE
            EXCLUDED.updated_at > public.competitions.updated_at
            OR (
                EXCLUDED.updated_at = public.competitions.updated_at
                AND EXCLUDED.deleted_at IS NOT NULL
                AND public.competitions.deleted_at IS NULL
            );
        GET DIAGNOSTICS v_n_comps = ROW_COUNT;
    END IF;

    -- 6. Profilo (campi testuali e vetrina, indipendenti dall'avatar)
    IF v_profile IS NOT NULL AND jsonb_typeof(v_profile) = 'object' THEN
        INSERT INTO public.profiles (
            user_id, display_name, bio, wca_id, main_event, main_cube,
            showcase, showcase_icons, algs, updated_at, server_seq
        )
        VALUES (
            v_uid,
            COALESCE(v_profile->>'name', ''),
            COALESCE(v_profile->>'bio', ''),
            COALESCE(v_profile->>'wca', ''),
            COALESCE(v_profile->>'main_event', ''),
            COALESCE(v_profile->>'main_cube', ''),
            CASE WHEN v_profile ? 'showcase' AND jsonb_typeof(v_profile->'showcase') <> 'null' THEN v_profile->'showcase' ELSE NULL END,
            COALESCE((v_profile->>'showcase_icons')::boolean, false),
            COALESCE(v_profile->'algs', '[]'::jsonb),
            LEAST(COALESCE((v_profile->>'updated_at')::bigint, 0), v_max_ts),
            nextval('public.sync_seq')
        )
        ON CONFLICT (user_id) DO UPDATE SET
            display_name   = EXCLUDED.display_name,
            bio            = EXCLUDED.bio,
            wca_id         = EXCLUDED.wca_id,
            main_event     = EXCLUDED.main_event,
            main_cube      = EXCLUDED.main_cube,
            showcase       = EXCLUDED.showcase,
            showcase_icons = EXCLUDED.showcase_icons,
            algs           = EXCLUDED.algs,
            updated_at     = EXCLUDED.updated_at,
            server_seq     = nextval('public.sync_seq')
        WHERE EXCLUDED.updated_at > public.profiles.updated_at;
        GET DIAGNOSTICS v_row_count = ROW_COUNT;
        v_p_applied := v_row_count > 0;
    END IF;

    -- 7. Metadati dell'avatar (percorso in Storage + hash SHA-256)
    IF v_avatar IS NOT NULL AND jsonb_typeof(v_avatar) = 'object' THEN
        INSERT INTO public.profiles (
            user_id, avatar_path, avatar_hash, avatar_updated_at, server_seq
        )
        VALUES (
            v_uid,
            COALESCE(v_avatar->>'path', ''),
            COALESCE(v_avatar->>'hash', ''),
            LEAST(COALESCE((v_avatar->>'updated_at')::bigint, 0), v_max_ts),
            nextval('public.sync_seq')
        )
        ON CONFLICT (user_id) DO UPDATE SET
            avatar_path       = EXCLUDED.avatar_path,
            avatar_hash       = EXCLUDED.avatar_hash,
            avatar_updated_at = EXCLUDED.avatar_updated_at,
            server_seq        = nextval('public.sync_seq')
        WHERE EXCLUDED.avatar_updated_at > public.profiles.avatar_updated_at;
        GET DIAGNOSTICS v_row_count = ROW_COUNT;
        v_a_applied := v_row_count > 0;
    END IF;

    SELECT value INTO v_min_version FROM public.app_config WHERE key = 'min_app_version';

    RETURN jsonb_build_object(
        'server_now', v_now_ms,
        'min_app_version', COALESCE(v_min_version, '0.1.0'),
        'applied', jsonb_build_object(
            'sessions', v_n_sessions,
            'solves', v_n_solves,
            'settings', v_n_settings,
            'goals', v_n_goals,
            'competitions', v_n_comps,
            'profile', v_p_applied,
            'avatar', v_a_applied
        )
    );
END;
$$;

CREATE OR REPLACE FUNCTION public.sync_pull_v1(p_since_seq bigint DEFAULT 0, p_limit integer DEFAULT 500)
RETURNS jsonb
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_uid         uuid := auth.uid();
    v_session_id  text := auth.jwt() ->> 'session_id';
    v_since       bigint := GREATEST(COALESCE(p_since_seq, 0), 0);
    v_limit       integer := LEAST(GREATEST(COALESCE(p_limit, 500), 1), 1000);
    v_now_ms      bigint := (extract(epoch FROM clock_timestamp()) * 1000)::bigint;
    v_min_version text;
    v_cutoff      bigint;
    v_has_more    boolean := false;
    v_total       integer := 0;
    v_sessions    jsonb;
    v_solves      jsonb;
    v_settings    jsonb;
    v_goals       jsonb;
    v_comps       jsonb;
    v_profile     jsonb;
BEGIN
    IF v_uid IS NULL THEN
        RAISE EXCEPTION 'unauthorized' USING ERRCODE = 'PT401';
    END IF;

    IF NOT EXISTS (SELECT 1 FROM auth.users WHERE id = v_uid AND deleted_at IS NULL) THEN
        RAISE EXCEPTION 'account_deleted' USING ERRCODE = 'PT401';
    END IF;

    IF v_session_id IS NOT NULL
       AND v_session_id ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
       AND NOT EXISTS (
           SELECT 1 FROM auth.sessions
           WHERE id = v_session_id::uuid
             AND user_id = v_uid
             AND (not_after IS NULL OR not_after > now())
       ) THEN
        RAISE EXCEPTION 'unauthorized' USING ERRCODE = 'PT401';
    END IF;

    PERFORM pg_advisory_xact_lock_shared(hashtextextended(v_uid::text, 0));

    -- Calcola la finestra di server_seq fino a v_limit righe complessive
    WITH all_seqs AS (
        (SELECT server_seq FROM public.sessions      WHERE user_id = v_uid AND server_seq > v_since ORDER BY server_seq LIMIT v_limit + 1)
        UNION ALL
        (SELECT server_seq FROM public.solves        WHERE user_id = v_uid AND server_seq > v_since ORDER BY server_seq LIMIT v_limit + 1)
        UNION ALL
        (SELECT server_seq FROM public.user_settings WHERE user_id = v_uid AND server_seq > v_since ORDER BY server_seq LIMIT v_limit + 1)
        UNION ALL
        (SELECT server_seq FROM public.goals         WHERE user_id = v_uid AND server_seq > v_since ORDER BY server_seq LIMIT v_limit + 1)
        UNION ALL
        (SELECT server_seq FROM public.competitions  WHERE user_id = v_uid AND server_seq > v_since ORDER BY server_seq LIMIT v_limit + 1)
        UNION ALL
        (SELECT server_seq FROM public.profiles      WHERE user_id = v_uid AND server_seq > v_since ORDER BY server_seq LIMIT v_limit + 1)
    ),
    ranked AS (
        SELECT server_seq, row_number() OVER (ORDER BY server_seq) AS rn
        FROM all_seqs
    )
    SELECT
        COUNT(*)::integer,
        MAX(server_seq) FILTER (WHERE rn <= v_limit)
    INTO v_total, v_cutoff
    FROM ranked
    WHERE rn <= v_limit + 1;

    SELECT value INTO v_min_version FROM public.app_config WHERE key = 'min_app_version';

    IF v_total = 0 OR v_cutoff IS NULL THEN
        RETURN jsonb_build_object(
            'server_now', v_now_ms,
            'min_app_version', COALESCE(v_min_version, '0.1.0'),
            'next_seq', v_since,
            'has_more', false,
            'sessions', '[]'::jsonb,
            'solves', '[]'::jsonb,
            'settings', '[]'::jsonb,
            'goals', '[]'::jsonb,
            'competitions', '[]'::jsonb,
            'profile', NULL
        );
    END IF;

    v_has_more := v_total > v_limit;

    -- Solve nella finestra
    SELECT COALESCE(jsonb_agg(jsonb_build_object(
        'id', id,
        'session_id', session_id,
        'ord', ord,
        'raw', raw,
        'penalty', penalty,
        'scramble', scramble,
        'date', date,
        'comment', comment,
        'case_id', case_id,
        'recon', recon,
        'updated_at', updated_at,
        'deleted_at', deleted_at
    ) ORDER BY server_seq), '[]'::jsonb)
    INTO v_solves
    FROM public.solves
    WHERE user_id = v_uid AND server_seq > v_since AND server_seq <= v_cutoff;

    -- Sessioni nella finestra + eventuali sessioni referenziate dalle solve di questa pagina
    SELECT COALESCE(jsonb_agg(jsonb_build_object(
        'id', s.id,
        'name', s.name,
        'event', s.event,
        'kind', s.kind,
        'training_set', s.training_set,
        'training_cases', s.training_cases,
        'position', s.position,
        'created', s.created,
        'used', s.used,
        'updated_at', s.updated_at,
        'deleted_at', s.deleted_at,
        'mobile', s.mobile
    ) ORDER BY s.server_seq), '[]'::jsonb)
    INTO v_sessions
    FROM public.sessions s
    WHERE s.user_id = v_uid
      AND (
          (s.server_seq > v_since AND s.server_seq <= v_cutoff)
          OR s.id IN (
              SELECT DISTINCT sv.session_id
              FROM public.solves sv
              WHERE sv.user_id = v_uid AND sv.server_seq > v_since AND sv.server_seq <= v_cutoff
          )
      );

    -- Impostazioni nella finestra
    SELECT COALESCE(jsonb_agg(jsonb_build_object(
        'key', key,
        'value', value,
        'updated_at', updated_at
    ) ORDER BY server_seq), '[]'::jsonb)
    INTO v_settings
    FROM public.user_settings
    WHERE user_id = v_uid AND server_seq > v_since AND server_seq <= v_cutoff;

    -- Obiettivi nella finestra
    SELECT COALESCE(jsonb_agg(jsonb_build_object(
        'id', id,
        'data', data,
        'updated_at', updated_at,
        'deleted_at', deleted_at
    ) ORDER BY server_seq), '[]'::jsonb)
    INTO v_goals
    FROM public.goals
    WHERE user_id = v_uid AND server_seq > v_since AND server_seq <= v_cutoff;

    -- Gare nella finestra
    SELECT COALESCE(jsonb_agg(jsonb_build_object(
        'id', id,
        'data', data,
        'updated_at', updated_at,
        'deleted_at', deleted_at
    ) ORDER BY server_seq), '[]'::jsonb)
    INTO v_comps
    FROM public.competitions
    WHERE user_id = v_uid AND server_seq > v_since AND server_seq <= v_cutoff;

    -- Profilo (se modificato nella finestra)
    SELECT jsonb_build_object(
        'name', display_name,
        'bio', bio,
        'wca', wca_id,
        'main_event', main_event,
        'main_cube', main_cube,
        'showcase', showcase,
        'showcase_icons', showcase_icons,
        'algs', algs,
        'updated_at', updated_at,
        'avatar', jsonb_build_object(
            'path', avatar_path,
            'hash', avatar_hash,
            'updated_at', avatar_updated_at
        )
    )
    INTO v_profile
    FROM public.profiles
    WHERE user_id = v_uid AND server_seq > v_since AND server_seq <= v_cutoff;

    RETURN jsonb_build_object(
        'server_now', v_now_ms,
        'min_app_version', COALESCE(v_min_version, '0.1.0'),
        'next_seq', v_cutoff,
        'has_more', v_has_more,
        'sessions', v_sessions,
        'solves', v_solves,
        'settings', v_settings,
        'goals', v_goals,
        'competitions', v_comps,
        'profile', v_profile
    );
END;
$$;

REVOKE ALL ON FUNCTION public.sync_push_v1(jsonb) FROM PUBLIC, anon;
REVOKE ALL ON FUNCTION public.sync_pull_v1(bigint, integer) FROM PUBLIC, anon;
GRANT EXECUTE ON FUNCTION public.sync_push_v1(jsonb) TO authenticated;
GRANT EXECUTE ON FUNCTION public.sync_pull_v1(bigint, integer) TO authenticated;
