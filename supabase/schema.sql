-- AirExpert SW — Supabase schema
-- 在 Supabase SQL Editor 貼上執行。anon key + 只允許 insert 的 RLS。

-- 機台主檔
create table machines (
  id uuid primary key,
  name text not null,
  model text,
  modbus_address int not null default 1,
  created_at timestamptz not null default now()
);

-- 時序讀數（每次輪詢一筆）
create table readings (
  id bigint generated always as identity primary key,
  machine_id uuid not null references machines(id),
  ts timestamptz not null,                 -- 裝置採集時間 (UTC)
  discharge_temp_c real, front_bearing_c real, rear_bearing_c real,
  supply_pressure_mpa real, system_pressure_mpa real,
  voltage_v real, main_current_a real, main_current_b real, main_current_c real,
  main_power_kw real, fan_power_kw real,
  main_energy_raw bigint, fan_energy_raw bigint,
  run_hours int, load_hours int, main_rpm int, fan_rpm int,
  run_state int, run_state_text text,
  warning_code int, fault_code int, fault_text text,
  raw jsonb,
  created_at timestamptz not null default now()
);
create index on readings (machine_id, ts desc);

-- RLS：只允許新增（anon key 外洩也只能 insert，不能讀/改/刪）
alter table machines enable row level security;
alter table readings enable row level security;
create policy ins_machines on machines for insert to anon with check (true);
create policy ins_readings on readings for insert to anon with check (true);
