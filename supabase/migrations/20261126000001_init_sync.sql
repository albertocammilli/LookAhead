-- Look Ahead — schema iniziale del cloud (sincronizzazione con Supabase)
--
-- Regole:
-- - SQLite locale resta la fonte di verità; questo schema è una copia sincronizzata.
-- - Chiave primaria composta (user_id, id) ovunque: isolamento rigoroso tra account,
--   anche con gli UUID deterministici importati dall'app Python o da csTimer.
-- - Cursore monotono lato server (public.sync_seq): immunità agli orologi sfasati dei client.
-- - L'app non legge né scrive direttamente nelle tabelle: passa solo dalle RPC versionate
--   sync_push_v1 / sync_pull_v1 (un'eventuale _v2 nascerà accanto senza rompere i vecchi client).

-- ---------------------------------------------------------------------------
-- 1. Sequenza monotona per il cursore di sincronizzazione
-- ---------------------------------------------------------------------------

CREATE SEQUENCE IF NOT EXISTS public.sync_seq;

-- ---------------------------------------------------------------------------
-- 2. Tabelle dati
-- ---------------------------------------------------------------------------

-- Profilo della persona (una riga per account: documento ProfileDoc + metadati avatar)
CREATE TABLE public.profiles (
    user_id           uuid PRIMARY KEY REFERENCES auth.users(id) ON DELETE CASCADE,
    display_name      text NOT NULL DEFAULT '',
    bio               text NOT NULL DEFAULT '',
    wca_id            text NOT NULL DEFAULT '',
    main_event        text NOT NULL DEFAULT '',
    main_cube         text NOT NULL DEFAULT '',
    showcase          jsonb,
    showcase_icons    boolean NOT NULL DEFAULT false,
    algs              jsonb NOT NULL DEFAULT '[]'::jsonb,
    avatar_path       text NOT NULL DEFAULT '',
    avatar_hash       text NOT NULL DEFAULT '',
    avatar_updated_at bigint NOT NULL DEFAULT 0,
    updated_at        bigint NOT NULL DEFAULT 0,
    server_seq        bigint NOT NULL DEFAULT nextval('public.sync_seq'),
    created_at        timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX profiles_sync_idx ON public.profiles (user_id, server_seq);

-- Sessioni (normali e Algorithm trainer)
CREATE TABLE public.sessions (
    user_id        uuid NOT NULL REFERENCES auth.users(id) ON DELETE CASCADE,
    id             uuid NOT NULL,
    name           text NOT NULL,
    event          text NOT NULL,
    kind           text NOT NULL CHECK (kind IN ('normal', 'training')),
    training_set   text NOT NULL DEFAULT '',
    training_cases jsonb NOT NULL DEFAULT '[]'::jsonb,
    position       integer NOT NULL,
    created        bigint NOT NULL,
    used           bigint NOT NULL,
    updated_at     bigint NOT NULL,
    deleted_at     bigint,
    server_seq     bigint NOT NULL DEFAULT nextval('public.sync_seq'),
    PRIMARY KEY (user_id, id)
);
CREATE INDEX sessions_sync_idx ON public.sessions (user_id, server_seq);

-- Solve (tempi, penalità, scramble, commenti, casi e ricostruzioni)
CREATE TABLE public.solves (
    user_id    uuid NOT NULL REFERENCES auth.users(id) ON DELETE CASCADE,
    id         uuid NOT NULL,
    session_id uuid NOT NULL,
    ord        bigint NOT NULL,
    raw        bigint NOT NULL,
    penalty    smallint NOT NULL CHECK (penalty IN (-1, 0, 2000)),
    scramble   text NOT NULL DEFAULT '',
    date       bigint NOT NULL,
    comment    text NOT NULL DEFAULT '',
    case_id    text NOT NULL DEFAULT '',
    recon      text NOT NULL DEFAULT '',
    updated_at bigint NOT NULL,
    deleted_at bigint,
    server_seq bigint NOT NULL DEFAULT nextval('public.sync_seq'),
    PRIMARY KEY (user_id, id),
    FOREIGN KEY (user_id, session_id) REFERENCES public.sessions (user_id, id) ON DELETE CASCADE
);
CREATE INDEX solves_sync_idx ON public.solves (user_id, server_seq);

-- Impostazioni sincronizzate (una riga per chiave; quelle del dispositivo restano locali)
CREATE TABLE public.user_settings (
    user_id    uuid NOT NULL REFERENCES auth.users(id) ON DELETE CASCADE,
    key        text NOT NULL,
    value      jsonb NOT NULL,
    updated_at bigint NOT NULL,
    server_seq bigint NOT NULL DEFAULT nextval('public.sync_seq'),
    PRIMARY KEY (user_id, key)
);
CREATE INDEX user_settings_sync_idx ON public.user_settings (user_id, server_seq);

-- Obiettivi (documento JSON versionato)
CREATE TABLE public.goals (
    user_id    uuid NOT NULL REFERENCES auth.users(id) ON DELETE CASCADE,
    id         uuid NOT NULL,
    data       jsonb NOT NULL,
    updated_at bigint NOT NULL,
    deleted_at bigint,
    server_seq bigint NOT NULL DEFAULT nextval('public.sync_seq'),
    PRIMARY KEY (user_id, id)
);
CREATE INDEX goals_sync_idx ON public.goals (user_id, server_seq);

-- Turni di gara WCA (documento JSON)
CREATE TABLE public.competitions (
    user_id    uuid NOT NULL REFERENCES auth.users(id) ON DELETE CASCADE,
    id         uuid NOT NULL,
    data       jsonb NOT NULL,
    updated_at bigint NOT NULL,
    deleted_at bigint,
    server_seq bigint NOT NULL DEFAULT nextval('public.sync_seq'),
    PRIMARY KEY (user_id, id)
);
CREATE INDEX competitions_sync_idx ON public.competitions (user_id, server_seq);

-- Configurazione del cloud (versione minima supportata dell'app)
CREATE TABLE public.app_config (
    key   text PRIMARY KEY,
    value text NOT NULL
);
INSERT INTO public.app_config (key, value)
VALUES ('min_app_version', '0.1.0')
ON CONFLICT (key) DO NOTHING;

-- ---------------------------------------------------------------------------
-- 3. Row Level Security e blocco dell'accesso diretto alle tabelle
-- ---------------------------------------------------------------------------

ALTER TABLE public.profiles      ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.sessions      ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.solves        ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.user_settings ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.goals         ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.competitions  ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.app_config    ENABLE ROW LEVEL SECURITY;

CREATE POLICY profiles_owner      ON public.profiles      FOR ALL TO authenticated USING (user_id = auth.uid()) WITH CHECK (user_id = auth.uid());
CREATE POLICY sessions_owner      ON public.sessions      FOR ALL TO authenticated USING (user_id = auth.uid()) WITH CHECK (user_id = auth.uid());
CREATE POLICY solves_owner        ON public.solves        FOR ALL TO authenticated USING (user_id = auth.uid()) WITH CHECK (user_id = auth.uid());
CREATE POLICY user_settings_owner ON public.user_settings FOR ALL TO authenticated USING (user_id = auth.uid()) WITH CHECK (user_id = auth.uid());
CREATE POLICY goals_owner         ON public.goals         FOR ALL TO authenticated USING (user_id = auth.uid()) WITH CHECK (user_id = auth.uid());
CREATE POLICY competitions_owner  ON public.competitions  FOR ALL TO authenticated USING (user_id = auth.uid()) WITH CHECK (user_id = auth.uid());

-- Nessun accesso diretto via PostgREST: ogni lettura/scrittura passa dalle RPC versionate.
REVOKE ALL ON TABLE public.profiles, public.sessions, public.solves, public.user_settings, public.goals, public.competitions, public.app_config FROM PUBLIC, anon, authenticated;
REVOKE ALL ON SEQUENCE public.sync_seq FROM PUBLIC, anon, authenticated;

-- ---------------------------------------------------------------------------
-- 4. RPC versionate: sync_push_v1 e sync_pull_v1
-- ---------------------------------------------------------------------------

CREATE OR REPLACE FUNCTION public.sync_push_v1(p_payload jsonb)
RETURNS jsonb
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_uid          uuid := auth.uid();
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
        RAISE EXCEPTION 'unauthorized' USING ERRCODE = '42501';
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

    -- 1. Sessioni (sempre prima delle solve per rispettare la chiave esterna)
    IF jsonb_array_length(v_sessions) > 0 THEN
        INSERT INTO public.sessions (
            user_id, id, name, event, kind, training_set, training_cases,
            position, created, used, updated_at, deleted_at, server_seq
        )
        SELECT
            v_uid,
            (item->>'id')::uuid,
            COALESCE(item->>'name', ''),
            COALESCE(item->>'event', '333'),
            COALESCE(item->>'kind', 'normal'),
            COALESCE(item->>'training_set', ''),
            COALESCE(item->'training_cases', '[]'::jsonb),
            COALESCE((item->>'position')::integer, 0),
            COALESCE((item->>'created')::bigint, 0),
            COALESCE((item->>'used')::bigint, 0),
            LEAST(COALESCE((item->>'updated_at')::bigint, 0), v_max_ts),
            CASE WHEN item->>'deleted_at' IS NULL THEN NULL ELSE LEAST((item->>'deleted_at')::bigint, v_max_ts) END,
            nextval('public.sync_seq')
        FROM jsonb_array_elements(v_sessions) AS item
        ON CONFLICT (user_id, id) DO UPDATE SET
            name           = EXCLUDED.name,
            event          = EXCLUDED.event,
            kind           = EXCLUDED.kind,
            training_set   = EXCLUDED.training_set,
            training_cases = EXCLUDED.training_cases,
            position       = EXCLUDED.position,
            created        = EXCLUDED.created,
            used           = EXCLUDED.used,
            updated_at     = EXCLUDED.updated_at,
            deleted_at     = EXCLUDED.deleted_at,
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
            COALESCE((item->>'raw')::bigint, 0),
            COALESCE((item->>'penalty')::smallint, 0),
            COALESCE(item->>'scramble', ''),
            COALESCE((item->>'date')::bigint, 0),
            COALESCE(item->>'comment', ''),
            COALESCE(item->>'case_id', ''),
            COALESCE(item->>'recon', ''),
            LEAST(COALESCE((item->>'updated_at')::bigint, 0), v_max_ts),
            CASE WHEN item->>'deleted_at' IS NULL THEN NULL ELSE LEAST((item->>'deleted_at')::bigint, v_max_ts) END,
            nextval('public.sync_seq')
        FROM jsonb_array_elements(v_solves) AS item
        ON CONFLICT (user_id, id) DO UPDATE SET
            session_id = EXCLUDED.session_id,
            ord        = EXCLUDED.ord,
            raw        = EXCLUDED.raw,
            penalty    = EXCLUDED.penalty,
            scramble   = EXCLUDED.scramble,
            date       = EXCLUDED.date,
            comment    = EXCLUDED.comment,
            case_id    = EXCLUDED.case_id,
            recon      = EXCLUDED.recon,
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
        RAISE EXCEPTION 'unauthorized' USING ERRCODE = '42501';
    END IF;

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
    -- (garantisce che il vincolo di chiave esterna su SQLite locale non fallisca mai a metà paginazione)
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
        'deleted_at', s.deleted_at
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

-- ---------------------------------------------------------------------------
-- 5. Storage: bucket privato per le immagini del profilo (<= 2 MB)
-- ---------------------------------------------------------------------------

INSERT INTO storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
VALUES (
    'avatars',
    'avatars',
    false,
    2097152,
    ARRAY['image/png', 'image/jpeg', 'image/webp', 'image/gif', 'image/bmp']
)
ON CONFLICT (id) DO NOTHING;

CREATE POLICY avatars_select_own ON storage.objects
    FOR SELECT TO authenticated
    USING (bucket_id = 'avatars' AND (storage.foldername(name))[1] = auth.uid()::text);

CREATE POLICY avatars_insert_own ON storage.objects
    FOR INSERT TO authenticated
    WITH CHECK (bucket_id = 'avatars' AND (storage.foldername(name))[1] = auth.uid()::text);

CREATE POLICY avatars_update_own ON storage.objects
    FOR UPDATE TO authenticated
    USING (bucket_id = 'avatars' AND (storage.foldername(name))[1] = auth.uid()::text)
    WITH CHECK (bucket_id = 'avatars' AND (storage.foldername(name))[1] = auth.uid()::text);

CREATE POLICY avatars_delete_own ON storage.objects
    FOR DELETE TO authenticated
    USING (bucket_id = 'avatars' AND (storage.foldername(name))[1] = auth.uid()::text);
