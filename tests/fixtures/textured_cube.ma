//Maya ASCII 2026 scene
//Name: textured_cube.ma
//Codeset: 65001
// Hand-written fixture for msc tests (docs/testing.md).
// The default "top" camera is placed as Maya saves it with Y up (ADR 0017).
// One 1x1x1 polygon cube without construction history:
// 8 vertices, 6 quads, 14 UVs in "map1", with a lambert whose color is the file
// texture textures/checker.png (relative to the scene), repeated 2 x 2.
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
createNode transform -n "pCube1";
createNode mesh -n "pCube1Shape" -p "pCube1";
	setAttr -k off ".v";
	setAttr ".vir" yes;
	setAttr ".vif" yes;
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr -s 14 ".uvst[0].uvsp[0:13]" -type "float2" 0.375 0 0.625 0 0.375 0.25
		 0.625 0.25 0.375 0.5 0.625 0.5 0.375 0.75 0.625 0.75 0.375 1 0.625 1 0.875 0
		 0.875 0.25 0.125 0 0.125 0.25;
	setAttr ".cuvs" -type "string" "map1";
	setAttr ".dcc" -type "string" "Ambient+Diffuse";
	setAttr -s 8 ".vt[0:7]"  -0.5 -0.5 0.5 0.5 -0.5 0.5 -0.5 0.5 0.5 0.5 0.5 0.5
		 -0.5 0.5 -0.5 0.5 0.5 -0.5 -0.5 -0.5 -0.5 0.5 -0.5 -0.5;
	setAttr -s 12 ".ed[0:11]"  0 1 0 2 3 0 4 5 0 6 7 0 0 2 0 1 3 0 2 4 0 3 5 0
		 4 6 0 5 7 0 6 0 0 7 1 0;
	setAttr -s 6 -ch 24 ".fc[0:5]" -type "polyFaces" 
		f 4 0 5 -2 -5
		mu 0 4 0 1 3 2
		f 4 1 7 -3 -7
		mu 0 4 2 3 5 4
		f 4 2 9 -4 -9
		mu 0 4 4 5 7 6
		f 4 3 11 -1 -11
		mu 0 4 6 7 9 8
		f 4 -12 -10 -8 -6
		mu 0 4 1 10 11 3
		f 4 10 4 6 8
		mu 0 4 12 0 2 13;
	setAttr ".cd" -type "dataPolyComponent" Index_Data Edge 0 ;
	setAttr ".cvd" -type "dataPolyComponent" Index_Data Vertex 0 ;
	setAttr ".pd[0]" -type "dataPolyComponent" Index_Data UV 0 ;
	setAttr ".hfd" -type "dataPolyComponent" Index_Data Face 0 ;
select -ne :time1;
	setAttr ".o" 1;
	setAttr ".unw" 1;
createNode lambert -n "checkerMat";
createNode shadingEngine -n "checkerSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
createNode file -n "checkerFile";
	setAttr ".ftn" -type "string" "textures/checker.png";
	setAttr ".cs" -type "string" "sRGB";
createNode place2dTexture -n "checkerPlace";
	setAttr ".re" -type "float2" 2 2 ;
connectAttr "checkerPlace.c" "checkerFile.c";
connectAttr "checkerPlace.tf" "checkerFile.tf";
connectAttr "checkerPlace.rf" "checkerFile.rf";
connectAttr "checkerPlace.mu" "checkerFile.mu";
connectAttr "checkerPlace.mv" "checkerFile.mv";
connectAttr "checkerPlace.s" "checkerFile.s";
connectAttr "checkerPlace.wu" "checkerFile.wu";
connectAttr "checkerPlace.wv" "checkerFile.wv";
connectAttr "checkerPlace.re" "checkerFile.re";
connectAttr "checkerPlace.of" "checkerFile.of";
connectAttr "checkerPlace.r" "checkerFile.ro";
connectAttr "checkerPlace.n" "checkerFile.n";
connectAttr "checkerPlace.vt1" "checkerFile.vt1";
connectAttr "checkerPlace.vt2" "checkerFile.vt2";
connectAttr "checkerPlace.vt3" "checkerFile.vt3";
connectAttr "checkerPlace.vc1" "checkerFile.vc1";
connectAttr "checkerPlace.o" "checkerFile.uv";
connectAttr "checkerPlace.ofs" "checkerFile.fs";
connectAttr "checkerFile.oc" "checkerMat.c";
connectAttr "checkerMat.oc" "checkerSG.ss";
connectAttr "pCube1Shape.iog" "checkerSG.dsm" -na;
// End of textured_cube.ma
