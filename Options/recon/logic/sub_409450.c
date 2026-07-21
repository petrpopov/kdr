// sub_409450 @ 0x409450   reasons: ["str:'system.video.driver'"]
int __thiscall sub_409450(HWND *this)
{
  LRESULT v1; // eax

  v1 = SendMessageA(*(this + 3), 0x147u, 0, 0);
  return sub_406D90("system.video.driver", v1);
}

