// config.cpp — reconstructed from Options.exe (sub_407C20 / sub_406380 / sub_404B40)
#include "core/config.hpp"

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>

namespace options {

void Config::loadDefaults() {
    // Mirror of sub_407C20 (DefaultConfig), same names/types/defaults.
    // --- ints (sub_406D90) ---
    setInt("system.video.driver", 0);
    setInt("system.video.device", 0);
    setInt("system.video.width", 1024);
    setInt("system.video.height", 768);
    setInt("system.video.bpp", 16);
    setInt("system.video.freq", 85);
    setInt("system.video.texquality", 0);
    setInt("system.video.mipmap", -1);
    setInt("system.video.windowed", 0);
    setInt("system.video.intel", 0);
    setInt("system.video.reflection", 1);
    setInt("system.sound.type", 0);
    setInt("system.video.triple", 0);
    setInt("system.video.shadowquality", 6);
    setInt("system.video.usecompressing", 0);
    setInt("system.video.tl_optimization", 0);
    setInt("system.video.lightmaps", 1);
    setInt("game.environment", 1);
    setInt("game.dynamic_lights", 1);
    setInt("game.mark_path", 1);
    setInt("game.mark_lands", 1);
    setInt("game.mark_exit_zone", 1);
    setInt("game.mark_wave_front", 1);
    setInt("game.marks_on_walls", 1);
    setInt("game.helper", 1);
    setInt("game.type", 2);
    // --- floats (sub_406F50) ---
    setFloat("system.input.sensitivity", 1.7f);
    setFloat("system.video.gamma", 1.0f);
    setFloat("system.video.effectsquality", 1.0f);
    setFloat("system.net.refreshtime", 10.0f);
    setFloat("game.anispeed", 3.0f);
    setFloat("game.camera_speed", 1.0f);
    setFloat("game.animaquality", 1.0f);
    // --- strings (sub_406BC0) ---
    setStr("game.mod", "");
}

int Config::getInt(const char* k, int def) const {
    auto it = ints_.find(k);
    return it == ints_.end() ? def : it->second;
}
float Config::getFloat(const char* k, float def) const {
    auto it = floats_.find(k);
    return it == floats_.end() ? def : it->second;
}
std::string Config::getStr(const char* k, const char* def) const {
    auto it = strs_.find(k);
    return it == strs_.end() ? std::string(def) : it->second;
}
void Config::setInt(const char* k, int v) {
    ints_[k] = v;
}
void Config::setFloat(const char* k, float v) {
    floats_[k] = v;
}
void Config::setStr(const char* k, const std::string& v) {
    strs_[k] = v;
}

bool Config::load(const std::string& path) {
    // VFile::load reads the whole file; we then parse `name "value"` lines and
    // route each key to whichever typed map already owns it (defaults first).
    FILE* f = std::fopen(path.c_str(), "rb");
    if (!f)
        return false;
    std::fseek(f, 0, SEEK_END);
    long n = std::ftell(f);
    std::fseek(f, 0, SEEK_SET);
    std::vector<char> buf(n > 0 ? n + 1 : 1, 0);
    if (n > 0 && std::fread(buf.data(), 1, n, f) != (size_t)n) {
        std::fclose(f);
        return false;
    }
    std::fclose(f);

    const char* p = buf.data();
    const char* end = p + (n > 0 ? n : 0);
    while (p < end) {
        // skip leading whitespace / newlines
        while (p < end && (*p == ' ' || *p == '\t' || *p == '\r' || *p == '\n'))
            ++p;
        const char* ks = p;
        while (p < end && *p != '"' && *p != '\n')
            ++p; // key up to the quote
        if (p >= end || *p != '"')
            break;
        const char* ke = p;
        while (ke > ks && (ke[-1] == ' ' || ke[-1] == '\t'))
            --ke; // trim
        std::string key(ks, ke);
        ++p; // opening quote
        const char* vs = p;
        while (p < end && *p != '"')
            ++p; // value up to closing quote
        std::string val(vs, p);
        if (p < end)
            ++p; // closing quote

        if (key.empty())
            continue;
        if (hasInt(key))
            setInt(key.c_str(), std::atoi(val.c_str()));
        else if (hasFloat(key))
            setFloat(key.c_str(), (float)std::atof(val.c_str()));
        else if (hasStr(key))
            setStr(key.c_str(), val);
        else
            setStr(key.c_str(), val); // unknown -> keep as string
    }
    return true;
}

bool Config::save(const std::string& path) const {
    FILE* f = std::fopen(path.c_str(), "wt");
    if (!f)
        return false;
    for (const auto& kv : ints_)
        std::fprintf(f, "%s \"%d\"\n", kv.first.c_str(), kv.second);
    for (const auto& kv : floats_)
        std::fprintf(f, "%s \"%f\"\n", kv.first.c_str(), kv.second);
    for (const auto& kv : strs_)
        std::fprintf(f, "%s \"%s\"\n", kv.first.c_str(), kv.second.c_str());
    std::fclose(f);
    return true;
}

} // namespace options
