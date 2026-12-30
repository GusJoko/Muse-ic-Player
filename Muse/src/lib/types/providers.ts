// Provider wire types matching the Rust `providers` backend.
// Rust serializes with `#[serde(rename_all = "camelCase")]`.

export interface ProviderInfo {
  id: string;
  name: string;
  description: string;
  available: boolean;
  defaultEnabled: boolean;
  note: string | null;
}

export interface ProviderTrack {
  id: string;
  title: string;
  artist: string | null;
  album: string | null;
  durationMs: number | null;
  thumbnailUrl?: string | null;
}

export interface ProviderConfigView {
  provider: string;
  baseUrl: string | null;
  username: string | null;
  hasSecret: boolean;
  enabled: boolean;
}
