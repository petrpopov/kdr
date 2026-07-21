// sub_407C20 @ 0x407c20   reasons: ["str:'game.mod'", "str:'system.video.driver'", "str:'system.video.width'"]
int sub_407C20()
{
  sub_406D90("system.video.driver", 0);
  sub_406D90("system.video.device", 0);
  sub_406D90("system.video.width", 1024);
  sub_406D90("system.video.height", 768);
  sub_406D90("system.video.bpp", 16);
  sub_406D90("system.video.freq", 85);
  sub_406D90("system.video.texquality", 0);
  sub_406D90("system.video.mipmap", -1);
  sub_406D90("system.video.windowed", 0);
  sub_406D90("system.video.intel", 0);
  sub_406D90("system.video.reflection", 1);
  sub_406F50("system.input.sensitivity", 1071225242);
  sub_406D90("system.sound.type", 0);
  sub_406F50("system.video.gamma", 1065353216);
  sub_406D90("system.video.triple", 0);
  sub_406F50("system.video.effectsquality", 1065353216);
  sub_406D90("system.video.shadowquality", 6);
  sub_406F50("system.net.refreshtime", 1092616192);
  sub_406F50("game.anispeed", 1077936128);
  sub_406F50("game.camera_speed", 1065353216);
  sub_406F50("game.animaquality", 1065353216);
  sub_406D90("system.video.usecompressing", 0);
  sub_406D90("system.video.tl_optimization", 0);
  sub_406D90("system.video.lightmaps", 1);
  sub_406D90("game.environment", 1);
  sub_406D90("game.dynamic_lights", 1);
  sub_406D90("game.mark_path", 1);
  sub_406D90("game.mark_lands", 1);
  sub_406D90("game.mark_exit_zone", 1);
  sub_406D90("game.mark_wave_front", 1);
  sub_406D90("game.marks_on_walls", 1);
  sub_406D90("game.helper", 1);
  sub_406D90("game.type", 2);
  return sub_406BC0("game.mod", &unk_40D733);
}

