//Maya ASCII 2026 scene
//Name: shaders.ma
//Codeset: 65001
// Hand-written fixture for msc tests (docs/testing.md).
// The default "top" camera is placed as Maya saves it with Y up (ADR 0017).
// One triangle per surface shader, each in its own shading group:
// lambert, blinn, phong, standardSurface, aiStandardSurface (Arnold; long
// attribute names) and surfaceShader (not supported: grey with a warning).
requires maya "2026";
requires -nodeType "aiStandardSurface" "mtoa" "5.4.0";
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
createNode transform -n "lambertTri";
	setAttr ".t" -type "double3" 0 0 0 ;
createNode mesh -n "lambertTriShape" -p "lambertTri";
	setAttr -s 3 ".vt[0:2]"  0 0 0 1 0 0 0 0 -1;
	setAttr -s 3 ".ed[0:2]"  0 1 0 1 2 0 2 0 0;
	setAttr ".fc[0]" -type "polyFaces" 
		f 3 0 1 2;
createNode transform -n "blinnTri";
	setAttr ".t" -type "double3" 2 0 0 ;
createNode mesh -n "blinnTriShape" -p "blinnTri";
	setAttr -s 3 ".vt[0:2]"  0 0 0 1 0 0 0 0 -1;
	setAttr -s 3 ".ed[0:2]"  0 1 0 1 2 0 2 0 0;
	setAttr ".fc[0]" -type "polyFaces" 
		f 3 0 1 2;
createNode transform -n "phongTri";
	setAttr ".t" -type "double3" 4 0 0 ;
createNode mesh -n "phongTriShape" -p "phongTri";
	setAttr -s 3 ".vt[0:2]"  0 0 0 1 0 0 0 0 -1;
	setAttr -s 3 ".ed[0:2]"  0 1 0 1 2 0 2 0 0;
	setAttr ".fc[0]" -type "polyFaces" 
		f 3 0 1 2;
createNode transform -n "standardTri";
	setAttr ".t" -type "double3" 6 0 0 ;
createNode mesh -n "standardTriShape" -p "standardTri";
	setAttr -s 3 ".vt[0:2]"  0 0 0 1 0 0 0 0 -1;
	setAttr -s 3 ".ed[0:2]"  0 1 0 1 2 0 2 0 0;
	setAttr ".fc[0]" -type "polyFaces" 
		f 3 0 1 2;
createNode transform -n "aiTri";
	setAttr ".t" -type "double3" 8 0 0 ;
createNode mesh -n "aiTriShape" -p "aiTri";
	setAttr -s 3 ".vt[0:2]"  0 0 0 1 0 0 0 0 -1;
	setAttr -s 3 ".ed[0:2]"  0 1 0 1 2 0 2 0 0;
	setAttr ".fc[0]" -type "polyFaces" 
		f 3 0 1 2;
createNode transform -n "unsupportedTri";
	setAttr ".t" -type "double3" 10 0 0 ;
createNode mesh -n "unsupportedTriShape" -p "unsupportedTri";
	setAttr -s 3 ".vt[0:2]"  0 0 0 1 0 0 0 0 -1;
	setAttr -s 3 ".ed[0:2]"  0 1 0 1 2 0 2 0 0;
	setAttr ".fc[0]" -type "polyFaces" 
		f 3 0 1 2;
createNode lambert -n "lambertMat";
	setAttr ".c" -type "float3" 0.2 0.4 0.6 ;
	setAttr ".dc" 0.5;
	setAttr ".it" -type "float3" 0.3 0.3 0.3 ;
	setAttr ".ic" -type "float3" 0.1 0 0 ;
createNode blinn -n "blinnMat";
	setAttr ".c" -type "float3" 1 1 1 ;
	setAttr ".sc" -type "float3" 0.9 0.8 0.7 ;
	setAttr ".ec" 0.25;
createNode phong -n "phongMat";
	setAttr ".cp" 30;
createNode standardSurface -n "standardMat";
	setAttr ".bc" -type "float3" 0.1 0.2 0.3 ;
	setAttr ".m" 1;
	setAttr ".sr" 0.4;
	setAttr ".sior" 1.6;
	setAttr ".e" 0.5;
	setAttr ".ec" -type "float3" 1 0.5 0 ;
	setAttr ".op" -type "float3" 0.5 0.5 0.5 ;
	setAttr ".ct" 0.25;
createNode aiStandardSurface -n "aiMat";
	setAttr ".baseColor" -type "float3" 0.5 0.25 1 ;
	setAttr ".metalness" 0.5;
	setAttr ".specularRoughness" 0.6;
createNode surfaceShader -n "unsupportedMat";
	setAttr ".oc" -type "float3" 1 0 1 ;
createNode shadingEngine -n "lambertSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
createNode shadingEngine -n "blinnSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
createNode shadingEngine -n "phongSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
createNode shadingEngine -n "standardSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
createNode shadingEngine -n "aiSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
createNode shadingEngine -n "unsupportedSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
connectAttr "lambertMat.oc" "lambertSG.ss";
connectAttr "lambertTriShape.iog" "lambertSG.dsm" -na;
connectAttr "blinnMat.oc" "blinnSG.ss";
connectAttr "blinnTriShape.iog" "blinnSG.dsm" -na;
connectAttr "phongMat.oc" "phongSG.ss";
connectAttr "phongTriShape.iog" "phongSG.dsm" -na;
connectAttr "standardMat.oc" "standardSG.ss";
connectAttr "standardTriShape.iog" "standardSG.dsm" -na;
connectAttr "aiMat.oc" "aiSG.ss";
connectAttr "aiTriShape.iog" "aiSG.dsm" -na;
connectAttr "unsupportedMat.oc" "unsupportedSG.ss";
connectAttr "unsupportedTriShape.iog" "unsupportedSG.dsm" -na;
// End of shaders.ma
