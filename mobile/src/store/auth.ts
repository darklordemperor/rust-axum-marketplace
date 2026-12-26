import { create } from 'zustand';

import type { UserDto } from '../lib/api';

const STORAGE_KEY = 'marketplace_mobile_session_v1';

interface PersistedSession {
  token: string | null;
  refreshToken: string | null;
  user: UserDto | null;
}

function loadInitialSession(): PersistedSession {
  try {
    if (typeof globalThis.localStorage !== 'undefined') {
      const raw = globalThis.localStorage.getItem(STORAGE_KEY);
      if (raw) return JSON.parse(raw) as PersistedSession;
    }
  } catch {
    // ignore storage errors on native runtimes without localStorage
  }
  return { token: null, refreshToken: null, user: null };
}

function persistSession(session: PersistedSession) {
  try {
    if (typeof globalThis.localStorage !== 'undefined') {
      if (session.token) {
        globalThis.localStorage.setItem(STORAGE_KEY, JSON.stringify(session));
      } else {
        globalThis.localStorage.removeItem(STORAGE_KEY);
      }
    }
  } catch {
    // ignore storage errors
  }
}

interface AuthState {
  token: string | null;
  refreshToken: string | null;
  user: UserDto | null;
  setSession: (token: string, refreshToken: string, user: UserDto) => void;
  updateTokens: (token: string, refreshToken: string) => void;
  logout: () => void;
}

const initial = loadInitialSession();

export const useAuthStore = create<AuthState>((set, get) => ({
  token: initial.token,
  refreshToken: initial.refreshToken,
  user: initial.user,
  setSession: (token, refreshToken, user) => {
    persistSession({ token, refreshToken, user });
    set({ token, refreshToken, user });
  },
  updateTokens: (token, refreshToken) => {
    const user = get().user;
    persistSession({ token, refreshToken, user });
    set({ token, refreshToken });
  },
  logout: () => {
    persistSession({ token: null, refreshToken: null, user: null });
    set({ token: null, refreshToken: null, user: null });
  },
}));
