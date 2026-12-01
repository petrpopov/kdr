black_car_1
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

black_car_2
{
	cull  back
	{
		map  textures/power_of_law/objects/auto_g2.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

cr_black_shad
{
	cull  back
	{
		map  textures/power_of_law/surface/groundfon.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

cr_plat01
{
	cull  back
	{
		map  textures/power_of_law/constr/cr_plat01.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

cr_plat02
{
	cull  back
	{
		map  textures/power_of_law/objects/cr_plat02.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
}

big_home_tile01
{
	cull  back
	{
		map  textures/power_of_law/walls/big_home_tile01.tga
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

window01
{
	cull  back
	{
		map  textures/power_of_law/windows_glasses/cr_winds01.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
	{
		map  textures/power_of_law/f_x/croad_ref.tga
		tcGen  reflection
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}
}

cr_floor01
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
		blendFunc SRC_ALPHA INV_SRC_ALPHA 
	}
}

cr_wall01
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

cr_wall02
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
		blendFunc    SRC_ALPHA INV_SRC_ALPHA
	}
}

cr_wall03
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
		map  textures/power_of_law/f_x/chrome_refl.tga
		tcGen  reflection
		blendFunc    SRC_ALPHA INV_SRC_ALPHA
	}
}

cr_tile01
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

cr_steps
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

cr_glass
{
	surfaceParam  nolightmap
	{
		map  textures/power_of_law/surface/groundfon.tga
		blendFunc  add
	}
	{
		map  textures/power_of_law/windows_glasses/lighted_window.tga
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	} 
	{
		map  textures/power_of_law/f_x/croad_ref.tga
		tcGen  reflection
		tcMod scale 0.1 0.1
		blendFunc  add
		AlphaFunc  Gt0
		depthWrite
		nomipmap
		nopicmip
	}
}

cr_sph_roof
{
	cull  back
	{
		map  textures/power_of_law/constr/cr_sph_part.tga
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

rekl01
{
	cull  back
//	{
//		map  textures/power_of_law/f_x/run_eff01.tga
//		tcMod scroll 0 0.25
//		blendFunc  ONE ZERO
//	}
	{
		map  textures/power_of_law/objects/cr_coll.tga  
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}
	{
		map  textures/power_of_law/f_x/mon_deg.tga
		tcMod  scale  60.000  150.000
		blendFunc  DST_COLOR SRC_COLOR
	}
	/*{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}*/
}


big_home_tile01_a
{
	cull  back
	{
		map  textures/power_of_law/walls/big_home_tile01.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
	{
		map  textures/power_of_law/f_x/sky_refl_alpha.tga
		tcGen  reflection
		blendFunc    SRC_ALPHA INV_SRC_ALPHA
	}
}

big_home_tile01_b
{
	cull  back
	{
		map  textures/power_of_law/walls/big_home_tile01.tga
		blendFunc  ONE ZERO
	}
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}  
	{
		map  textures/power_of_law/f_x/sky_refl_alpha.tga
		tcGen  reflection
		blendFunc   SRC_ALPHA INV_SRC_ALPHA
	}
}

big_home_tile01_c
{
	cull  back
	{
		map  textures/power_of_law/walls/big_home_tile01.tga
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

big_home_tile01_d
{
	cull  back
	{
		map  textures/power_of_law/walls/big_home_tile01.tga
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

cr_sig_light
{
	cull  back
	surfaceParam  nolightmap
	{
		map  textures/power_of_law/f_x/sig_light.tga
		blendFunc  ONE ZERO
	}
	{
		map  textures/power_of_law/f_x/run_eff02.tga
		tcMod  scale  1.000  0.010
		tcMod  scroll 0 1
		blendFunc  DST_COLOR SRC_COLOR
	}
}

down_monitor
{
	{
		map  textures/power_of_law/f_x/cr_downent.tga
		tcMod scroll 0 -0.5
		
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  Gt0
		//depthWrite
		nomipmap
		nopicmip
	}  
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}
	{
		map  textures/power_of_law/f_x/vid_noise02.tga

		tcMod scroll -1 0.5
		tcMod scale 1 0.5		

		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  Gt0
		depthWrite
	}
}

cr44
{
	{
		map  textures/power_of_law/f_x/cr44.tga
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  Gt0
		//depthWrite
		nomipmap
		nopicmip
	}
	{
		map  textures/power_of_law/f_x/vid_noise02.tga

		tcMod scroll -1 0.2
		tcMod scale 1 1		

		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  Gt0
		depthWrite
	}
	{
		map  textures/power_of_law/f_x/vid_noise.tga

		tcMod scroll 0.1 -0.2
		tcMod scale 1 1		

		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  Gt0
		depthWrite
	}	
	{
		map  textures/power_of_law/f_x/vid_noise01.tga

		tcMod scroll -0.1 0.2
		tcMod scale 2 2		

		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  Gt0
		depthWrite
	}
}

dark_glass
{
	cull  back
	{
		map  textures/power_of_law/windows_glasses/dark_op.tga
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
	{
		map  textures/power_of_law/surface/groundfon.tga
		blendFunc blend
	}	
	{
		map  textures/power_of_law/f_x/sky_refl.tga
		tcGen  reflection
		blendFunc add
	}
}

cr_rekl
{
	cull  back
	{
		map  textures/power_of_law/f_x/cr_rekl.tga
		blendFunc  ONE ZERO
	}
	{
		map  textures/power_of_law/f_x/mon_deg.tga
		tcMod  scale  80.000  80.000
		blendFunc  DST_COLOR SRC_COLOR
	}

	{
		map  textures/power_of_law/f_x/vid_noise.tga

		tcMod scroll 1 0.1
		tcMod scale 3 3		

		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  Gt0
		depthWrite
	}

	{
		map  textures/power_of_law/f_x/vid_noise02.tga

		tcMod scroll -1 -0.05
		tcMod scale 3 3		

		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  Gt0
		depthWrite
	}
/*
	{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}*/
}


cloud
{
	{
		map  textures/power_of_law/f_x/cloud_mask.tga
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
		AlphaFunc  Gt0
		//depthWrite
		nomipmap
		nopicmip
	}

	{
		map  textures/power_of_law/f_x/cloud01.tga
		tcMod scale 2 2 
		tcMod scroll 0.01 0.01
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}
}

benq_rekl
{
	cull  back
//	{
//		map  textures/power_of_law/f_x/run_eff_lil.tga
//		tcMod scroll 0 0.25
//		blendFunc  ONE ZERO
//	}
	{
		map  textures/power_of_law/objects/cr_coll.tga
		blendFunc  SRC_ALPHA INV_SRC_ALPHA
	}
	{
		map  textures/power_of_law/f_x/mon_deg.tga
		tcMod  scale  60.000  150.000
		blendFunc  DST_COLOR SRC_COLOR
	}
	/*{
		map  $lightmap
		blendFunc  DST_COLOR SRC_COLOR
	}*/
}

