-- The browser that opened Discord's page, as the hash of a cookie only it holds:
-- the page Discord sends the reader back to must be opened by the same one, or a
-- link sent to someone else would sign its sender in as them.
ALTER TABLE discord_link ADD COLUMN browser TEXT;
