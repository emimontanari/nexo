-- Audiences by segment (T5 of `odd/tasks/segmentacion.md`, issue #102; S2,
-- S5 and S8): whom a publication of the Muro or Noticias is addressed to.
--
-- Until now `posts.department_id` said it: NULL, the whole company; or one
-- área. An audience names any values of the axes of the segmentation (0047):
-- áreas, positions, sedes and the company's own. Its people are the active
-- ones who have, in every axis it names, any of the values it names there.
-- The rule lives in the application (`src/segments/audience/ssr.rs`); the
-- tables hold what it names.
--
--   * `audiences`: one of a company. What is addressed to it points at it;
--     NULL there is the whole company.
--
--   * `audience_values`: the values it names, one a row and each once: an
--     área, a position, a sede, or a value with its axis. Every key carries
--     the company, so an audience never names another company's, and the
--     value's key carries its axis. Nothing cascades from a value: one that
--     an audience names is not deleted (the server refuses first, with the
--     reason; S8 archives it instead). They go with their audience. An
--     audience without values reaches nobody.
--
-- Every existing publication keeps its people: NULL stays the whole company,
-- and an área becomes an audience with that one value. An área of another
-- company (no write path ever stored one, but no key prevented it) becomes
-- an audience without values: only Administrador read such a publication,
-- and so it stays. `posts.department_id` then goes: one source of truth.
-- Every other column stays as it was.

CREATE TABLE audiences (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    CONSTRAINT audiences_tenant_id_id_key UNIQUE (tenant_id, id)
);

CREATE TABLE audience_values (
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    audience_id UUID NOT NULL,
    department_id UUID NULL,
    position_id UUID NULL,
    location_id UUID NULL,
    axis_id UUID NULL,
    value_id UUID NULL,
    CONSTRAINT audience_values_one_value_check CHECK (
        num_nonnulls(department_id, position_id, location_id, value_id) = 1
        AND (axis_id IS NULL) = (value_id IS NULL)
    ),
    CONSTRAINT audience_values_once_key UNIQUE NULLS NOT DISTINCT
        (tenant_id, audience_id, department_id, position_id, location_id, value_id),
    CONSTRAINT audience_values_audience_fk
        FOREIGN KEY (tenant_id, audience_id) REFERENCES audiences (tenant_id, id)
        ON DELETE CASCADE,
    CONSTRAINT audience_values_department_fk
        FOREIGN KEY (tenant_id, department_id) REFERENCES departments (tenant_id, id),
    CONSTRAINT audience_values_position_fk
        FOREIGN KEY (tenant_id, position_id) REFERENCES positions (tenant_id, id),
    CONSTRAINT audience_values_location_fk
        FOREIGN KEY (tenant_id, location_id) REFERENCES locations (tenant_id, id),
    CONSTRAINT audience_values_value_fk
        FOREIGN KEY (tenant_id, axis_id, value_id)
        REFERENCES segment_values (tenant_id, axis_id, id)
);

-- Who names a value: what refuses its deletion.
CREATE INDEX audience_values_department_idx ON audience_values (tenant_id, department_id)
    WHERE department_id IS NOT NULL;
CREATE INDEX audience_values_position_idx ON audience_values (tenant_id, position_id)
    WHERE position_id IS NOT NULL;
CREATE INDEX audience_values_location_idx ON audience_values (tenant_id, location_id)
    WHERE location_id IS NOT NULL;
CREATE INDEX audience_values_value_idx ON audience_values (tenant_id, axis_id, value_id)
    WHERE value_id IS NOT NULL;

ALTER TABLE posts ADD COLUMN audience_id UUID NULL;

UPDATE posts SET audience_id = gen_random_uuid() WHERE department_id IS NOT NULL;

INSERT INTO audiences (id, tenant_id)
SELECT audience_id, tenant_id FROM posts WHERE audience_id IS NOT NULL;

INSERT INTO audience_values (tenant_id, audience_id, department_id)
SELECT p.tenant_id, p.audience_id, d.id
FROM posts p
JOIN departments d ON d.id = p.department_id AND d.tenant_id = p.tenant_id;

ALTER TABLE posts
    ADD CONSTRAINT posts_audience_fk
        FOREIGN KEY (tenant_id, audience_id) REFERENCES audiences (tenant_id, id),
    DROP COLUMN department_id;

CREATE INDEX posts_audience_idx ON posts (tenant_id, audience_id) WHERE audience_id IS NOT NULL;
