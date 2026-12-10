-- The hat a figure wears, per profile per figure (openspec AS.2106, design
-- decision 8): the scripts' own `pp_Hat` word, the hat's number and one, 0
-- bare. The original keeps it on the toy; ours keeps it beside the row's
-- experience and gold, written and dropped under the same generation. Every
-- row a family already has comes through bare.

ALTER TABLE figure_instances ADD COLUMN hat INTEGER NOT NULL DEFAULT 0;
