//Maya ASCII 2026 scene
//Name: texture_inputs.ma
//Codeset: 65001
// Hand-written fixture for msc tests (docs/testing.md).
// The default "top" camera is placed as Maya saves it with Y up (ADR 0017).
// One triangle per material, with file textures on different shader inputs
// (all textures/checker.png, relative to the scene):
// - blinnMat: color (colorGain 0.5), transparency (outTransparency), eccentricity (outColorR)
// - standardMat: base color (base 0.5), metalness (outAlpha), tangent-space normal map (bump2d)
// - placedMat: color through a place2dTexture (repeat, offset, rotate, wrap, mirror)
// - warnMat: a ramp on color, a height bump, and a missing file on incandescence (warnings)
requires maya "2026";
currentUnit -l centimeter -a degree -t film;
fileInfo "application" "maya";
fileInfo "product" "Maya 2026";
fileInfo "version" "2026";
createNode transform -s -n "top";
	setAttr ".v" no;
	setAttr ".t" -type "double3" 0 1000.1 0 ;
	setAttr ".r" -type "double3" -90 0 0 ;
createNode camera -s -n "topShape" -p "top";
	setAttr ".o" yes;
createNode transform -n "blinnTri";
	setAttr ".t" -type "double3" 0 0 0 ;
createNode mesh -n "blinnTriShape" -p "blinnTri";
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr -s 3 ".uvst[0].uvsp[0:2]" -type "float2" 0 0 1 0 0 1;
	setAttr ".cuvs" -type "string" "map1";
	setAttr -s 3 ".vt[0:2]"  0 0 0 1 0 0 0 0 -1;
	setAttr -s 3 ".ed[0:2]"  0 1 0 1 2 0 2 0 0;
	setAttr ".fc[0]" -type "polyFaces" 
		f 3 0 1 2
		mu 0 3 0 1 2;
createNode transform -n "standardTri";
	setAttr ".t" -type "double3" 2 0 0 ;
createNode mesh -n "standardTriShape" -p "standardTri";
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr -s 3 ".uvst[0].uvsp[0:2]" -type "float2" 0 0 1 0 0 1;
	setAttr ".cuvs" -type "string" "map1";
	setAttr -s 3 ".vt[0:2]"  0 0 0 1 0 0 0 0 -1;
	setAttr -s 3 ".ed[0:2]"  0 1 0 1 2 0 2 0 0;
	setAttr ".fc[0]" -type "polyFaces" 
		f 3 0 1 2
		mu 0 3 0 1 2;
createNode transform -n "placedTri";
	setAttr ".t" -type "double3" 4 0 0 ;
createNode mesh -n "placedTriShape" -p "placedTri";
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr -s 3 ".uvst[0].uvsp[0:2]" -type "float2" 0 0 1 0 0 1;
	setAttr ".cuvs" -type "string" "map1";
	setAttr -s 3 ".vt[0:2]"  0 0 0 1 0 0 0 0 -1;
	setAttr -s 3 ".ed[0:2]"  0 1 0 1 2 0 2 0 0;
	setAttr ".fc[0]" -type "polyFaces" 
		f 3 0 1 2
		mu 0 3 0 1 2;
createNode transform -n "warnTri";
	setAttr ".t" -type "double3" 6 0 0 ;
createNode mesh -n "warnTriShape" -p "warnTri";
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr -s 3 ".uvst[0].uvsp[0:2]" -type "float2" 0 0 1 0 0 1;
	setAttr ".cuvs" -type "string" "map1";
	setAttr -s 3 ".vt[0:2]"  0 0 0 1 0 0 0 0 -1;
	setAttr -s 3 ".ed[0:2]"  0 1 0 1 2 0 2 0 0;
	setAttr ".fc[0]" -type "polyFaces" 
		f 3 0 1 2
		mu 0 3 0 1 2;
createNode blinn -n "blinnMat";
createNode standardSurface -n "standardMat";
	setAttr ".b" 0.5;
createNode lambert -n "placedMat";
createNode lambert -n "warnMat";
createNode file -n "blinnColor";
	setAttr ".ftn" -type "string" "textures/checker.png";
	setAttr ".cg" -type "float3" 0.5 0.5 0.5 ;
createNode file -n "blinnTransparency";
	setAttr ".ftn" -type "string" "textures/checker.png";
createNode file -n "blinnEccentricity";
	setAttr ".ftn" -type "string" "textures/checker.png";
createNode file -n "standardBase";
	setAttr ".ftn" -type "string" "textures/checker.png";
createNode file -n "standardMetal";
	setAttr ".ftn" -type "string" "textures/checker.png";
createNode file -n "standardNormal";
	setAttr ".ftn" -type "string" "textures/checker.png";
	setAttr ".cs" -type "string" "Raw";
createNode file -n "placedColor";
	setAttr ".ftn" -type "string" "textures/checker.png";
createNode file -n "warnBump";
	setAttr ".ftn" -type "string" "textures/checker.png";
createNode file -n "warnMissing";
	setAttr ".ftn" -type "string" "textures/missing.png";
createNode ramp -n "warnRamp";
createNode bump2d -n "standardBump";
	setAttr ".bi" 1;
createNode bump2d -n "warnHeight";
createNode place2dTexture -n "placedPlace";
	setAttr ".re" -type "float2" 2 3 ;
	setAttr ".of" -type "float2" 0.25 0 ;
	setAttr ".ro" 90;
	setAttr ".wu" no;
	setAttr ".mv" yes;
createNode shadingEngine -n "blinnSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
createNode shadingEngine -n "standardSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
createNode shadingEngine -n "placedSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
createNode shadingEngine -n "warnSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
connectAttr "placedPlace.c" "placedColor.c";
connectAttr "placedPlace.tf" "placedColor.tf";
connectAttr "placedPlace.rf" "placedColor.rf";
connectAttr "placedPlace.mu" "placedColor.mu";
connectAttr "placedPlace.mv" "placedColor.mv";
connectAttr "placedPlace.s" "placedColor.s";
connectAttr "placedPlace.wu" "placedColor.wu";
connectAttr "placedPlace.wv" "placedColor.wv";
connectAttr "placedPlace.re" "placedColor.re";
connectAttr "placedPlace.of" "placedColor.of";
connectAttr "placedPlace.r" "placedColor.ro";
connectAttr "placedPlace.n" "placedColor.n";
connectAttr "placedPlace.vt1" "placedColor.vt1";
connectAttr "placedPlace.vt2" "placedColor.vt2";
connectAttr "placedPlace.vt3" "placedColor.vt3";
connectAttr "placedPlace.vc1" "placedColor.vc1";
connectAttr "placedPlace.o" "placedColor.uv";
connectAttr "placedPlace.ofs" "placedColor.fs";
connectAttr "blinnColor.oc" "blinnMat.c";
connectAttr "blinnTransparency.ot" "blinnMat.it";
connectAttr "blinnEccentricity.ocr" "blinnMat.ec";
connectAttr "standardBase.oc" "standardMat.bc";
connectAttr "standardMetal.oa" "standardMat.m";
connectAttr "standardNormal.oa" "standardBump.bv";
connectAttr "standardBump.o" "standardMat.n";
connectAttr "placedColor.oc" "placedMat.c";
connectAttr "warnRamp.oc" "warnMat.c";
connectAttr "warnBump.oa" "warnHeight.bv";
connectAttr "warnHeight.o" "warnMat.n";
connectAttr "warnMissing.oc" "warnMat.ic";
connectAttr "blinnMat.oc" "blinnSG.ss";
connectAttr "blinnTriShape.iog" "blinnSG.dsm" -na;
connectAttr "standardMat.oc" "standardSG.ss";
connectAttr "standardTriShape.iog" "standardSG.dsm" -na;
connectAttr "placedMat.oc" "placedSG.ss";
connectAttr "placedTriShape.iog" "placedSG.dsm" -na;
connectAttr "warnMat.oc" "warnSG.ss";
connectAttr "warnTriShape.iog" "warnSG.dsm" -na;
// End of texture_inputs.ma
