-- Comunicación interna: the social wall (posts) and the institutional
-- news channel share one table segmented by `kind`.
CREATE TABLE posts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    author_id UUID NOT NULL REFERENCES employees(id),
    kind TEXT NOT NULL DEFAULT 'post' CHECK (kind IN ('post','news')),
    title TEXT,
    body TEXT NOT NULL CHECK (length(trim(body)) > 0 AND length(body) <= 2000),
    department_id UUID REFERENCES departments(id), -- NULL = toda la comunidad
    pinned BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX posts_kind_created_idx ON posts(kind, created_at DESC);

CREATE TABLE post_comments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    post_id UUID NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    author_id UUID NOT NULL REFERENCES employees(id),
    body TEXT NOT NULL CHECK (length(trim(body)) > 0 AND length(body) <= 2000),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX post_comments_post_idx ON post_comments(post_id, created_at);

CREATE TABLE post_reactions (
    post_id UUID NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    employee_id UUID NOT NULL REFERENCES employees(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (post_id, employee_id)
);
