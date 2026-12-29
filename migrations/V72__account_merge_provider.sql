-- The provider that proved control of the other account. The merge request
-- must not choose the provider of the session it receives.
ALTER TABLE account_merge_offer ADD COLUMN provider TEXT;
