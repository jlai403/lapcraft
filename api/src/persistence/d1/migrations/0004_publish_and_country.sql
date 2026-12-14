-- A lap is either local or published; there is no hidden unlisted state.
-- The driver's country rides with the row so the board can show a flag.
drop index if exists laps_board;
alter table laps drop column visibility;
create index laps_board on laps(track_id, lap_time_ms, id) where state = 'published';

alter table laps add column driver_country text;
