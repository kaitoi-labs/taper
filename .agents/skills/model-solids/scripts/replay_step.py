"""Offscreen Open CASCADE viewport. All visible surfaces and edges come from STEP."""
from math import cos, sin, radians
import os
from pathlib import Path
import sys


def window(display, w, h):
    if sys.platform == "darwin":
        import ctypes
        from OCP.Cocoa import Cocoa_Window
        # Cocoa needs an application even for a never-mapped OCCT window.
        app = ctypes.CDLL("/System/Library/Frameworks/AppKit.framework/AppKit")
        app.NSApplicationLoad()
        return Cocoa_Window("STEP", 0, 0, w, h)
    if os.environ.get("DISPLAY"):
        from OCP.Xw import Xw_Window
        return Xw_Window(display, "STEP", 0, 0, w, h)
    raise ValueError("Provide --cad with a matching CAD view on this platform")


def capture(step, path, angles, size):
    from OCP.AIS import AIS_InteractiveContext, AIS_Shape
    from OCP.Aspect import Aspect_DisplayConnection, Aspect_TOL_SOLID
    from OCP.IFSelect import IFSelect_RetDone
    from OCP.OpenGl import OpenGl_GraphicDriver
    from OCP.Prs3d import Prs3d_LineAspect
    from OCP.Quantity import Quantity_Color, Quantity_TOC_RGB
    from OCP.STEPControl import STEPControl_Reader
    from OCP.V3d import V3d_Viewer
    from PIL import Image

    reader = STEPControl_Reader()
    if reader.ReadFile(step) != IFSelect_RetDone or not reader.TransferRoots():
        raise ValueError("Could not open STEP")
    display = Aspect_DisplayConnection()
    viewer = V3d_Viewer(OpenGl_GraphicDriver(display))
    viewer.SetDefaultLights()
    viewer.SetLightOn()
    context = AIS_InteractiveContext(viewer)
    view = viewer.CreateView()
    surface = window(display, 2*size[0], 2*size[1])
    surface.SetVirtual(True)
    view.SetWindow(surface)
    view.SetBackgroundColor(Quantity_Color(.82,.88,.90,Quantity_TOC_RGB))
    part = AIS_Shape(reader.OneShape())
    part.SetColor(Quantity_Color(.44,.65,.75,Quantity_TOC_RGB))
    part.SetOwnDeviationCoefficient(.00015)
    part.SetOwnDeviationAngle(.15)
    part.Attributes().SetFaceBoundaryDraw(True)
    ink = Quantity_Color(.018,.046,.068,Quantity_TOC_RGB)
    part.Attributes().SetFaceBoundaryAspect(Prs3d_LineAspect(ink,Aspect_TOL_SOLID,2.3))
    part.SetDisplayMode(1)
    context.Display(part,False)
    az, el = map(radians,angles)
    view.SetProj(sin(az)*cos(el),-cos(az)*cos(el),sin(el))
    view.SetUp(-sin(az)*sin(el),cos(az)*sin(el),cos(el))
    view.FitAll(.06,False)
    view.ZFitAll()
    view.Redraw()
    if not view.Dump(path):
        raise ValueError("STEP capture unavailable")
    with Image.open(path) as image:
        if image.convert("L").getextrema()[1]-image.convert("L").getextrema()[0] < 20:
            raise ValueError("Empty STEP capture")
        image.thumbnail(size, Image.Resampling.LANCZOS)
        reduced = image.copy()
    reduced.save(Path(path))


if __name__ == "__main__":
    src,dst,az,el,w,h = sys.argv[1:]
    capture(src,dst,(float(az),float(el)),(int(w),int(h)))
