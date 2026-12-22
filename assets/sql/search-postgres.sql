-- Optional record search extension 1, beside records extension 1 or 2.
-- Writers keep running: apply as the schema owner, let `neosian records
-- index` finish, then restart the servers, which detect it once.
-- Grant the servers SELECT on its four tables; the role that indexes also
-- INSERT on record_search and record_search_blocks and UPDATE on
-- record_search_turns. Storing a turn needs no grant here.
BEGIN;
DO $install$
DECLARE versions integer[];
BEGIN
    IF to_regclass('{{schema}}.neosian_records') IS NULL THEN
        RAISE EXCEPTION 'record search requires records extension 1 or 2';
    END IF;
    SELECT array_agg(version) INTO versions FROM {{schema}}.neosian_records;
    IF versions IS DISTINCT FROM ARRAY[1] AND versions IS DISTINCT FROM ARRAY[2] THEN
        RAISE EXCEPTION 'expected records extension 1 or 2, found %', versions;
    END IF;
END; $install$;

CREATE TABLE IF NOT EXISTS {{schema}}.neosian_record_search (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    version   integer NOT NULL
);
INSERT INTO {{schema}}.neosian_record_search (version) VALUES (1)
    ON CONFLICT (singleton) DO NOTHING;

-- One row per visible turn stored as records. Its deletion with the turn's
-- mapping removes everything the search holds of that turn, whichever
-- statement hides or erases it.
CREATE TABLE IF NOT EXISTS {{schema}}.record_search_turns (
    conversation_id text        NOT NULL,
    turn            integer     NOT NULL,
    created_at      timestamptz NOT NULL,
    queued_at       timestamptz NOT NULL DEFAULT clock_timestamp(),
    next_seq        integer     NOT NULL DEFAULT 0 CHECK (next_seq >= 0),
    done            boolean     NOT NULL DEFAULT false,
    PRIMARY KEY (conversation_id, turn),
    FOREIGN KEY (conversation_id, turn)
        REFERENCES {{schema}}.record_turns (conversation_id, turn) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS record_search_waiting
    ON {{schema}}.record_search_turns (created_at DESC) WHERE NOT done;

-- A record's folded text in pieces cut at white space; piece -1 is a call's
-- name. `length` is the whole record's, as the ranking counts it.
CREATE TABLE IF NOT EXISTS {{schema}}.record_search (
    conversation_id text    NOT NULL,
    turn            integer NOT NULL,
    seq             integer NOT NULL,
    piece           integer NOT NULL,
    kind            text    NOT NULL,
    length          bigint  NOT NULL,
    folded          text    COLLATE "C" NOT NULL,
    PRIMARY KEY (conversation_id, turn, seq, piece),
    FOREIGN KEY (conversation_id, turn)
        REFERENCES {{schema}}.record_search_turns (conversation_id, turn) ON DELETE CASCADE
);

-- A fingerprint of about 16,000 bytes of a turn's pieces, from its first
-- piece to its last: a search reads these and then only the pieces of the
-- blocks they name. Rows are added and deleted, never changed, so indexing a
-- turn costs the same however long its conversation is. PLAIN keeps every
-- fingerprint in its row, where a scan reads it without a second lookup.
CREATE TABLE IF NOT EXISTS {{schema}}.record_search_blocks (
    conversation_id text    NOT NULL,
    turn            integer NOT NULL,
    seq             integer NOT NULL,
    piece           integer NOT NULL,
    last_seq        integer NOT NULL,
    last_piece      integer NOT NULL,
    grams           bytea   NOT NULL,
    PRIMARY KEY (conversation_id, turn, seq, piece),
    FOREIGN KEY (conversation_id, turn)
        REFERENCES {{schema}}.record_search_turns (conversation_id, turn) ON DELETE CASCADE
);
ALTER TABLE {{schema}}.record_search_blocks ALTER COLUMN grams SET STORAGE PLAIN;

-- Runs as the schema owner: a writer that was granted nothing here yet must
-- still store its turns.
CREATE OR REPLACE FUNCTION {{schema}}.record_search_queue() RETURNS trigger
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $fn$
BEGIN
    INSERT INTO {{schema}}.record_search_turns (conversation_id, turn, created_at)
        SELECT conversation_id, turn, created_at FROM added;
    RETURN NULL;
END; $fn$;
REVOKE ALL ON FUNCTION {{schema}}.record_search_queue() FROM PUBLIC;
CREATE OR REPLACE TRIGGER record_search_queue AFTER INSERT ON {{schema}}.record_turns
    REFERENCING NEW TABLE AS added FOR EACH STATEMENT
    EXECUTE FUNCTION {{schema}}.record_search_queue();

-- The trigger's lock holds back new turns until this commit, so none is
-- missed between the two statements.
INSERT INTO {{schema}}.record_search_turns (conversation_id, turn, created_at)
    SELECT conversation_id, turn, created_at FROM {{schema}}.record_turns
    ON CONFLICT (conversation_id, turn) DO NOTHING;
COMMIT;
