import { create } from 'zustand';

import type { UserDto } from '../lib/api';

interface AuthState {
  token: string | null;
  refreshToken: string | null;
  user: UserDto | null;
  setSession: (token: string, refreshToken: string, user: UserDto) => void;
  logout: () => void;
}

export const useAuthStore = create<AuthState>((set) => ({
  token: null,
  refreshToken: null,
  user: null,
  setSession: (token, refreshToken, user) => set({ token, refreshToken, user }),
  logout: () => set({ token: null, refreshToken: null, user: null }),
}));
