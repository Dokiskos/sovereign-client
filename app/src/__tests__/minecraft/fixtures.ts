import type { McProfileView } from "../../api";

export const profile = (over: Partial<McProfileView> = {}): McProfileView => ({
  id: "p1",
  name: "Survival",
  kind: "custom",
  pack_origin: null,
  from_modpack: null,
  mc_version: "1.21.1",
  loader: "fabric",
  loader_version: "0.16.10",
  created: 0,
  last_played: null,
  art: null,
  ram_mb: null,
  jvm_args: null,
  resolution: null,
  launcher_version_id: "doki-p1",
  art_src: null,
  mod_count: 12,
  installing: false,
  error: null,
  ...over,
});
