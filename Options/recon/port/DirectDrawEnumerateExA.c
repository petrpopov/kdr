// DirectDrawEnumerateExA @ 0x40a81e   reasons: ['imp:DirectDrawEnumerateExA']
// attributes: thunk
HRESULT __stdcall DirectDrawEnumerateExA(LPDDENUMCALLBACKEXA lpCallback, LPVOID lpContext, DWORD dwFlags)
{
  return __imp_DirectDrawEnumerateExA(lpCallback, lpContext, dwFlags);
}

