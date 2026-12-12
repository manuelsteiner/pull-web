-- A bag's flavour profile, the roaster's tasting notes, as Beanconqueror's
-- `aromatics`: one text, notes separated by ", " (pull_domain::flavour).
ALTER TABLE beans ADD COLUMN aromatics TEXT NOT NULL DEFAULT '' CHECK (length(aromatics) <= 600);
