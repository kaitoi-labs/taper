"""Keep the original STEP checker command and imports available from a checkout."""
from importlib.util import spec_from_file_location
from pathlib import Path
import sys

checker = Path(__file__).resolve().parents[1] / ".agents/skills/model-solids/tools/check_fit.py"
spec_from_file_location(__name__, checker).loader.exec_module(sys.modules[__name__])
