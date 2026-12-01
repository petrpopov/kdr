
of_gr_tile01
{
	cull  back
	{
		map  textures/power_of_law/tile/off_big_tile01.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

of_gr_floor
{
	cull  back
	{
		map  textures/power_of_law/floors/off_out_floor.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

of_gr_objects
{
	cull  back
	{
		map  textures/power_of_law/objects/off_objts01.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

of_gr_cwall01
{
	cull  back
	{
		map  textures/power_of_law/walls/tech_met_wall01.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

of_gr_grid02
{
	{
		map  textures/power_of_law/tile/grid_vert_2.tga
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  GE128
		depthWrite
		nomipmap
		nopicmip
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

of_gr_light01
{
	cull  back
	{
		map  textures/power_of_law/lights/red_light.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

helic_pl
{    
	{
		map  textures/power_of_law/tile/helic_plat.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
	cull  back
	{
		map  textures/power_of_law/f_x/helic_lights.tga
		tcMod scroll 0 -0.3
		blendFunc  add
	}
}

st_border
{
	cull  back
	{
		map  textures/power_of_law/tile/stair_bord.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

met_step
{
	cull  back
	{
		map  textures/power_of_law/objects/met_step.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

big_dysplay
{
	cull  none
	{
		map  textures/power_of_law/f_x/vid_noise02.tga
		tcMod scroll 0.1 0.15
		
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  Gt0
		depthWrite
		nomipmap
		nopicmip
	}
	{
		map  textures/power_of_law/f_x/delichi_sign.tga
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}	

	{
		map  textures/power_of_law/f_x/vid_noise.tga
		tcMod scroll 0.1 0.15
		
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  Gt0
		depthWrite
		nomipmap
		nopicmip
	}
	{
		map  textures/power_of_law/f_x/vid_noise01.tga
		tcMod scroll -0.1 -0.15
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}
	/*{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}*/
}

small_dysplay01
{
	cull  none
	{
		map  textures/power_of_law/f_x/vid_noise.tga
		tcMod  scale  3  2
		tcMod scroll 0.5 0.5

		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  Gt0
		//depthWrite
		nomipmap
		nopicmip
	}
	{
		map  textures/power_of_law/f_x/vid_noise01.tga
		tcMod  scale  2  2
		tcMod scroll -0.4 -0.3		

		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

small_dysplay02
{
	cull  none
	{
		map  textures/power_of_law/f_x/vid_noise02.tga
		tcMod  scale  0.0  3
		tcMod scroll 0.0 -0.4		
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  Gt0
		//depthWrite
		nomipmap
		nopicmip
	}
	{
		map  textures/power_of_law/f_x/delichi_help.tga
		tcMod scroll 0.0 0.1		
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}


	{
		map  textures/power_of_law/f_x/vid_noise.tga
		tcMod  scale  3  2
		tcMod scroll 0.5 0.5
		blendFunc  SRC_ALPHA INV_SRC_ALPHA	
	}
	{
		map  textures/power_of_law/f_x/vid_noise01.tga
		tcMod  scale  2  2
		tcMod scroll -0.4 -0.3		
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}
}

vert_met_wall
{
	cull  back
	{
		map  textures/power_of_law/walls/vert_met_wall01.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

chrome_tile
{
	cull  back
	{
		map  textures/power_of_law/tile/chrom_met.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

wall
{
	cull  back
	{    
    depthWrite
		map  textures/power_of_law/surface/big_of_wall.tga
		tcMod  scale  1  1
    blendFunc  ONE ZERO
//		blendFunc  SRC_ALPHA INV_SRC_ALPHA
//		AlphaFunc  gt0
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}	
//	{
//		map  textures/power_of_law/f_x/chrome_refl.tga
//		tcGen  reflection
//		tcMod  scale  4  4
//		blendFunc  SRC_ALPHA INV_SRC_ALPHA
//		AlphaFunc  gt0
//	}
//	{
//		map  textures/power_of_law/f_x/ref_mask01.tga
//		tcMod  scale  1  1
//		blendFunc  SRC_ALPHA INV_SRC_ALPHA
//		AlphaFunc  gt0
//	}
	{
		map  textures/power_of_law/f_x/sky_refl_alpha.tga
		tcMod  scale  1  1
		//tcMod scroll 0.01 0.02
		tcGen  reflection
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}
}

dark_metall
{
	cull  back
	{
		map  textures/power_of_law/tile/dark_metall.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

chrome_wall01
{
	cull  back
	{
		map  textures/power_of_law/walls/hi_met_wall01.tga
    blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
	{
		map  textures/power_of_law/f_x/blue_refl.tga
		tcGen  reflection
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}
}

blue_refl
{
	{
		map  textures/power_of_law/f_x/Sh_green.tga //sky_refl_alpha.tga
		tcGen  reflection
		tcMod scale 0.1 0.1
		blendFunc  add//SRC_ALPHA INV_SRC_ALPHA
		/*AlphaFunc  Gt0
		depthWrite
		nomipmap
		nopicmip*/
	}  
	{
		map  textures/power_of_law/f_x/sky_refl_alpha.tga
		tcGen  reflection
		tcMod scale 0.1 0.1
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  Gt0
		depthWrite
		nomipmap
		nopicmip
	}   
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

floor01
{
	cull  back
	{
		map  textures/power_of_law/floors/hi_met_floor_01.tga
    blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}  
	{
		map  textures/power_of_law/f_x/sky_refl_alpha.tga
		tcGen  reflection
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}
}

chrome_wall02
{
	cull  back
	{
		map  textures/power_of_law/walls/hi_met_wall02.tga
    blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	} 
	{
		map  textures/power_of_law/f_x/sky_refl_alpha.tga
		tcGen  reflection
		blendFunc  SRC_ALPHA INV_SRC_ALPHA		
	}
}

dark_wall01
{
	cull  back
	{
		map  textures/power_of_law/f_x/stlamp_13.tga
		blendFunc  ONE ZERO
	}
	{
		map  textures/power_of_law/walls/dark_wall01.tga
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

dark_wall02
{
	cull  none
	{
		map  textures/power_of_law/f_x/blue_refl.tga
		tcGen  reflection
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  Gt0
		//depthWrite
		//nomipmap
		//nopicmip
	}
	{
		map  textures/power_of_law/surface/GroundFon.tga
		blendFunc  ZERO ONE
	}
	{
		map  textures/power_of_law/walls/dark_wnd_wall02.tga
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

chrome_wall03
{
	cull  back
	{
		map  textures/power_of_law/walls/hi_met_wall03.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}   
	{
		map  textures/power_of_law/f_x/sky_refl_alpha.tga
		tcGen  reflection
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}
}

floor02
{
	cull  back
	{
		map  textures/power_of_law/floors/hi_met_floor_02.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

elev_wall
{
	cull  back
	{
		map  textures/power_of_law/walls/elev_wall01.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

inn_wall_01
{
	cull  back
	{
		map  textures/power_of_law/walls/hi_inn_wall01.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

mwt_ferm
{
	cull  back
	{
		map  textures/power_of_law/tile/hi_met_ferm.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

hi_sto
{
	cull  back
	{
		map  textures/power_of_law/tile/hi_sto.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

inn_elevator
{
	cull  back
	{
		map  textures/power_of_law/tile/hi_inn_elev.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

inn_elev_base
{
	cull  back
	{
		map  textures/power_of_law/tile/hf_elev_base.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

wo_a_door
{
	cull  none
	{
		map  textures/power_of_law/f_x/blue_refl.tga
		tcGen  reflection
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}
	{
		map  textures/power_of_law/surface/GroundFon.tga
		blendFunc  add
	}
	{
		map  textures/power_of_law/doors/del_doors.tga
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

delichi_logo
{
	cull  back
	{
		map  textures/power_of_law/objects/delichi_main_logo.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

aerodesk
{
	cull  back
	{
		map  textures/power_of_law/objects/airdesk.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

sm_objts
{
	{
		map  textures/power_of_law/objects/sm_objts.tga
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  GE128
		depthWrite
		nomipmap
		nopicmip
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

met_cl_wall01
{
	cull  back
	{
		map  textures/power_of_law/walls/hi_met_wall04.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

met_cl_wall02
{
	cull  back
	{
		map  textures/power_of_law/walls/hi_met_wall05.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

met_cl_wall03
{
	cull  back
	{
		map  textures/power_of_law/walls/hi_met_wall06.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

police_car
{
	cull  back
	{
		map  textures/power_of_law/objects/autopolice.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

g_car
{
	cull  back
	{
		map  textures/power_of_law/objects/auto_g.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

CRFur_MetalShad
{
	cull  back
	{
		map  textures/power_of_law/misc/metpart22.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

CRFur_Metal_2Shad
{
	cull  back
	{
		map  textures/power_of_law/misc/metpart25.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

CRFur_CoverShad
{
	cull  back
	{
		map  textures/power_of_law/furniture/chair_4.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

CRFur_Cover_2
{
	cull  back
	{
		map  textures/power_of_law/furniture/caseside_1.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

SFurn_Case_FShad
{
	cull  back
	{
		map  textures/power_of_law/furniture/case_1.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

SFurn_Case_SShad
{
	cull  back
	{
		map  textures/power_of_law/furniture/caseside_1.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

SFurn_Case_F2Shad
{
	cull  back
	{
		map  textures/power_of_law/furniture/case_11.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

SFurn_Case_F3Shad
{
	cull  back
	{
		map  textures/power_of_law/furniture/case_12.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

SFurn_MetalShad
{
	cull  back
	{
		map  textures/power_of_law/furniture/save_wall.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

SFurn_SeatShad
{
	cull  back
	{
		map  textures/power_of_law/furniture/chair_4.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

PFSafe_1FShad
{
	cull  back
	{
		map  textures/power_of_law/furniture/save_door.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

PFSafe_1SShad
{
	cull  back
	{
		map  textures/power_of_law/furniture/save_wall.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

PFCase_1SShad
{
	cull  back
	{
		map  textures/power_of_law/furniture/case_2s.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

PFCase_1FShad
{
	cull  back
	{
		map  textures/power_of_law/furniture/case_2f.tga
		tcMod  scale  3.000  1.000
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

PFCase_1TShad
{
	cull  back
	{
		map  textures/power_of_law/furniture/case_2t.tga
		tcMod  scale  3.000  1.000
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

PFSurf_1Shad
{
	cull  back
	{
		map  textures/power_of_law/brick/polosy.tga
		tcMod  scale  3.000  2.000
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

PFMetal_1Shad
{
	cull  back
	{
		map  textures/power_of_law/surface/metal_3.tga
		tcMod  scale  3.000  3.000
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

PFMetal_2Shad
{
	cull  back
	{
		map  textures/power_of_law/surface/metal_5.tga
		tcMod  scale  3.000  3.000
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

CS_ScreenShad
{
	cull  back
	{
		map  textures/power_of_law/devices/tvscreen.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

CS_CoverShad
{
	cull  back
	{
		map  textures/power_of_law/furniture/caseside_1.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

CS_ConsoleShad
{
	cull  back
	{
		map  textures/power_of_law/devices/console2.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

phone_terminal
{
	{
		map  textures/power_of_law/objects/phone_terminal.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

met_perf_floor
{
	cull  back
	{
		map  textures/power_of_law/floors/perf_br.tga
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  GE128
		depthWrite
		nomipmap
		nopicmip
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

gate01
{
	cull  back
	{
		map  textures/power_of_law/doors/hi_gate.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

oops_1
{
	cull  back
	{
		map  textures/power_of_law/tech/ist.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

undgr_ribb_floor
{
	cull  back
	{
		map  textures/power_of_law/floors/oct_floor.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

tubes
{
	cull  back
	{
		map  textures/power_of_law/tile/old_met_cc.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

br_mg_tank_shad
{
	cull  back
	{
		map  textures/power_of_law/cars/br_mg_tank.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

br_big_boss_shad
{
	cull  back
	{
		map  textures/power_of_law/units/big_boss/br_big_boss.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}