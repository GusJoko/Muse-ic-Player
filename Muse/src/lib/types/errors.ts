// Keep in sync with src-tauri/src/error.rs.

export type ErrorCode =
  | "INVALID_PATH"
  | "INVALID_VOLUME"
  | "INVALID_SEEK"
  | "AUDIO_DEVICE"
  | "DECODE_FAILED"
  | "AUDIO_THREAD_UNAVAILABLE"
  | "DATABASE_ERROR"
  | "INVALID_FOLDER"
  | "TRACK_NOT_FOUND"
  | "SCAN_ALREADY_RUNNING"
  | "SCAN_NOT_FOUND"
  | "SCAN_UNAVAILABLE"
  | "PLAYLIST_NOT_FOUND"
  | "INVALID_PLAYLIST_NAME"
  | "INVALID_PLAYLIST_ORDER"
  | "INVALID_PROVIDER"
  | "PROVIDER_NOT_CONFIGURED"
  | "PROVIDER_ERROR"
  | "PROVIDER_UNSUPPORTED"
  | "UNKNOWN";

export interface AppError {
  code: ErrorCode;
  message: string;
}

/** Normalizes anything an invoke/listener can reject with into an AppError. */
export function toAppError(error: unknown): AppError {
  if (typeof error === "object" && error !== null && "code" in error && "message" in error) {
    const { code, message } = error as { code: unknown; message: unknown };
    if (typeof code === "string" && typeof message === "string") {
      return { code: code as ErrorCode, message };
    }
  }
  if (typeof error === "string") {
    return { code: "UNKNOWN", message: error };
  }
  return { code: "UNKNOWN", message: "Unexpected error" };
}
